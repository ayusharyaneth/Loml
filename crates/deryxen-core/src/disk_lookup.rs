//! Disk lookup, scan, cleanup and duplicate detection helpers.
//!
//! The scan keeps its results in memory as plain data so the UI can browse
//! them without depending on a database. Large drives are scanned on a
//! background thread and progress is reported through channels.

use crate::format;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;
use walkdir::WalkDir;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum FileCategory {
    Applications,
    Documents,
    Images,
    Videos,
    Audio,
    Archives,
    DiskImages,
    Temporary,
    Code,
    Data,
    Other,
}

impl FileCategory {
    pub fn label(&self) -> &'static str {
        match self {
            FileCategory::Applications => "Applications",
            FileCategory::Documents => "Documents",
            FileCategory::Images => "Images",
            FileCategory::Videos => "Videos",
            FileCategory::Audio => "Audio",
            FileCategory::Archives => "Archives",
            FileCategory::DiskImages => "Disk images",
            FileCategory::Temporary => "Temporary",
            FileCategory::Code => "Code",
            FileCategory::Data => "Data",
            FileCategory::Other => "Other",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DriveInfo {
    pub root: String,
    pub name: String,
    pub kind: String,
    pub filesystem: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_bytes: u64,
}

#[cfg(windows)]
pub fn list_drives() -> Vec<DriveInfo> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetVolumeInformationW,
    };
    let mut out = Vec::new();
    for letter in b'A'..=b'Z' {
        let root = format!("{}:\\", letter as char);
        let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
        let dtype = unsafe { GetDriveTypeW(wide.as_ptr()) };
        // DRIVE_NO_ROOT_DIR == 1
        if dtype == 1 {
            continue;
        }
        let mut total: u64 = 0;
        let mut free: u64 = 0;
        let mut avail: u64 = 0;
        let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free) };
        if ok == 0 || total == 0 {
            continue;
        }
        let mut vol_name = vec![0u16; 261];
        let mut fs_name = vec![0u16; 261];
        let mut serial = 0u32;
        let mut max_comp = 0u32;
        let mut flags = 0u32;
        let _ = unsafe {
            GetVolumeInformationW(
                wide.as_ptr(),
                vol_name.as_mut_ptr(),
                vol_name.len() as u32,
                &mut serial,
                &mut max_comp,
                &mut flags,
                fs_name.as_mut_ptr(),
                fs_name.len() as u32,
            )
        };
        let name = OsString::from_wide(&vol_name)
            .to_string_lossy()
            .trim_matches(char::from(0))
            .to_string();
        let fs = OsString::from_wide(&fs_name)
            .to_string_lossy()
            .trim_matches(char::from(0))
            .to_string();
        let kind = match dtype {
            2 => "Removable",
            3 => "Fixed",
            4 => "Network",
            5 => "CD-ROM",
            6 => "RAM disk",
            _ => "Unknown",
        }
        .to_string();
        let label = if name.is_empty() {
            format!("Drive {}", letter as char)
        } else {
            name
        };
        out.push(DriveInfo {
            root,
            name: label,
            kind,
            filesystem: if fs.is_empty() {
                "Unknown".to_string()
            } else {
                fs
            },
            total_bytes: total,
            free_bytes: free,
            used_bytes: total.saturating_sub(free),
        });
    }
    out
}

#[cfg(not(windows))]
pub fn list_drives() -> Vec<DriveInfo> {
    let (total, free) = statvfs_space("/");
    vec![DriveInfo {
        root: "/".to_string(),
        name: "Root".to_string(),
        kind: "Fixed".to_string(),
        filesystem: "Unknown".to_string(),
        total_bytes: total,
        free_bytes: free,
        used_bytes: total.saturating_sub(free),
    }]
}

#[cfg(not(windows))]
fn statvfs_space(path: &str) -> (u64, u64) {
    use std::ffi::CString;
    use std::os::raw::c_ulong;
    #[repr(C)]
    struct statvfs {
        f_bsize: c_ulong,
        f_frsize: c_ulong,
        f_blocks: u64,
        f_bfree: u64,
        f_bavail: u64,
        f_files: u64,
        f_ffree: u64,
        f_favail: u64,
        f_fsid: c_ulong,
        f_flag: c_ulong,
        f_namemax: c_ulong,
        _pad: [c_ulong; 6],
    }
    extern "C" {
        fn statvfs(path: *const std::os::raw::c_char, buf: *mut statvfs) -> i32;
    }
    let cpath = match CString::new(path) {
        Ok(p) => p,
        Err(_) => return (0, 0),
    };
    let mut buf: statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { statvfs(cpath.as_ptr(), &mut buf) };
    if rc != 0 {
        return (0, 0);
    }
    let frsize = if buf.f_frsize == 0 {
        buf.f_bsize
    } else {
        buf.f_frsize
    };
    (
        buf.f_blocks.saturating_mul(frsize),
        buf.f_bfree.saturating_mul(frsize),
    )
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileEntry {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub allocated: u64,
    pub modified: Option<i64>,
    pub is_dir: bool,
    pub extension: String,
    pub category: FileCategory,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FolderSummary {
    pub path: String,
    pub name: String,
    pub parent: Option<String>,
    pub size: u64,
    pub file_count: u64,
    pub dir_count: u64,
    pub modified: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScanProgress {
    pub scanned_files: u64,
    pub scanned_dirs: u64,
    pub bytes: u64,
    pub current: String,
    pub done: bool,
    pub cancelled: bool,
    pub error_count: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScanResult {
    pub root: String,
    pub started: i64,
    pub finished: i64,
    pub files: Vec<FileEntry>,
    pub folders: Vec<FolderSummary>,
    pub total_bytes: u64,
    pub total_files: u64,
    pub total_dirs: u64,
    pub errors: Vec<String>,
    pub cancelled: bool,
}

pub fn classify_extension(name: &str) -> FileCategory {
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    if ext.is_empty() {
        return FileCategory::Other;
    }
    match ext.as_str() {
        "exe" | "msi" | "app" | "dll" | "so" | "dylib" => FileCategory::Applications,
        "doc" | "docx" | "pdf" | "txt" | "rtf" | "odt" | "xls" | "xlsx" | "ppt" | "pptx"
        | "csv" | "md" => FileCategory::Documents,
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "svg" | "webp" | "tiff" | "ico" | "heic" => {
            FileCategory::Images
        }
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" => FileCategory::Videos,
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" => FileCategory::Audio,
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "tgz" => FileCategory::Archives,
        "iso" | "img" | "dmg" | "vhd" | "vhdx" => FileCategory::DiskImages,
        "tmp" | "temp" | "log" | "bak" | "old" | "crdownload" | "part" => FileCategory::Temporary,
        "rs" | "c" | "cpp" | "h" | "hpp" | "java" | "kt" | "py" | "js" | "ts" | "tsx" | "jsx"
        | "go" | "cs" | "swift" | "rb" | "php" | "html" | "css" | "json" | "xml" | "yaml"
        | "yml" | "toml" => FileCategory::Code,
        "db" | "sqlite" | "sqlite3" | "bin" | "dat" => FileCategory::Data,
        _ => FileCategory::Other,
    }
}

fn modified_ts(meta: &fs::Metadata) -> Option<i64> {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
}

fn allocated_size(size: u64) -> u64 {
    if size == 0 {
        0
    } else {
        size.div_ceil(4096) * 4096
    }
}

fn normalize_scan_root(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return trimmed.to_string();
    }
    // A bare drive letter ("C" or "C:") means the whole drive, not the
    // process's current directory on that drive.
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() == 1 && chars[0].is_ascii_alphabetic() {
        return format!("{}:\\", chars[0].to_ascii_uppercase());
    }
    if chars.len() == 2 && chars[1] == ':' && chars[0].is_ascii_alphabetic() {
        return format!("{}:\\", chars[0].to_ascii_uppercase());
    }
    let path = Path::new(trimmed);
    // Look up a bare folder name from the user's home directory, mirroring the
    // reference scanner's behaviour.
    if !path.exists() && !path.is_absolute() {
        if let Some(home) = dirs::home_dir() {
            let candidate = home.join(trimmed);
            if candidate.exists() {
                return candidate.to_string_lossy().to_string();
            }
        }
    }
    trimmed.to_string()
}

#[derive(Clone)]
struct DirEntryInfo {
    name: String,
    is_dir: bool,
    is_symlink: bool,
    size: u64,
    allocated: u64,
    modified: Option<i64>,
    hidden: bool,
}

#[cfg(windows)]
fn list_dir(path: &str) -> std::io::Result<Vec<DirEntryInfo>> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::ERROR_NO_MORE_FILES;
    use windows_sys::Win32::Storage::FileSystem::{
        FileFullDirectoryInfo, GetFileInformationByHandleEx, FILE_ATTRIBUTE_DIRECTORY,
        FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FULL_DIR_INFO, FILE_LIST_DIRECTORY, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE,
    };

    let handle = std::fs::OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    let mut out = Vec::new();
    let mut buffer = vec![0u64; 8 * 1024];
    let bytes = std::mem::size_of_val(buffer.as_slice()) as u32;
    loop {
        let filled = unsafe {
            GetFileInformationByHandleEx(
                handle.as_raw_handle(),
                FileFullDirectoryInfo,
                buffer.as_mut_ptr().cast(),
                bytes,
            )
        };
        if filled == 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
                return Ok(out);
            }
            return Err(err);
        }
        let mut offset = 0usize;
        loop {
            let (record, name) = unsafe {
                let start = buffer.as_ptr().cast::<u8>().add(offset);
                let record =
                    start.cast::<windows_sys::Win32::Storage::FileSystem::FILE_FULL_DIR_INFO>();
                let name_ptr = std::ptr::addr_of!((*record).FileName).cast::<u16>();
                let length = (*record).FileNameLength as usize / 2;
                (&*record, std::slice::from_raw_parts(name_ptr, length))
            };
            let entry_name = String::from_utf16_lossy(name);
            if entry_name != "." && entry_name != ".." {
                const SYMLINK: u32 = 0xA000_000C;
                const JUNCTION: u32 = 0xA000_0003;
                let has = |attr: u32| record.FileAttributes & attr != 0;
                let is_reparse = has(FILE_ATTRIBUTE_REPARSE_POINT)
                    && matches!(record.EaSize, SYMLINK | JUNCTION);
                let is_dir = has(FILE_ATTRIBUTE_DIRECTORY) && !is_reparse;
                let hidden = has(FILE_ATTRIBUTE_HIDDEN);
                let modified = {
                    const UNIX_EPOCH_STEPS: i64 = 116_444_736_000_000_000;
                    Some(((record.LastWriteTime as i64 - UNIX_EPOCH_STEPS) / 10_000_000) as i64)
                };
                let (size, allocated) = if is_dir {
                    (0, 0)
                } else {
                    (record.EndOfFile as u64, record.AllocationSize as u64)
                };
                out.push(DirEntryInfo {
                    name: entry_name,
                    is_dir,
                    is_symlink: is_reparse,
                    size,
                    allocated: if allocated == 0 && size > 0 {
                        size
                    } else {
                        allocated
                    },
                    modified,
                    hidden,
                });
            }
            if record.NextEntryOffset == 0 {
                break;
            }
            offset += record.NextEntryOffset as usize;
        }
    }
}

#[cfg(not(windows))]
fn list_dir(path: &str) -> std::io::Result<Vec<DirEntryInfo>> {
    let mut out = Vec::new();
    for found in std::fs::read_dir(path)? {
        let found = found?;
        let name = found.file_name().to_string_lossy().to_string();
        let meta = found.metadata().ok();
        let sym_meta = std::fs::symlink_metadata(found.path()).ok();
        let is_symlink = sym_meta
            .as_ref()
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false) && !is_symlink;
        let hidden = name.starts_with('.');
        let size = if is_dir {
            0
        } else {
            sym_meta.as_ref().map(|m| m.len()).unwrap_or(0)
        };
        let allocated = if is_dir { 0 } else { allocated_size(size) };
        let modified = sym_meta.as_ref().and_then(modified_ts);
        out.push(DirEntryInfo {
            name,
            is_dir,
            is_symlink,
            size,
            allocated,
            modified,
            hidden,
        });
    }
    Ok(out)
}

pub fn scan_path(
    root: &str,
    max_depth: Option<usize>,
    include_hidden: bool,
    cancel: &AtomicBool,
    progress_tx: std::sync::mpsc::Sender<ScanProgress>,
) -> ScanResult {
    let started = Utc::now().timestamp();
    let mut files = Vec::new();
    let mut folders: BTreeMap<String, FolderSummary> = BTreeMap::new();
    let mut errors = Vec::new();
    let mut progress = ScanProgress::default();

    let scan_root = normalize_scan_root(root);
    // Use the path returned by the filesystem for the root so that child paths
    // and parent paths agree exactly.
    let root = scan_root.clone();

    // Ensure root folder exists. It is inserted again later if the walk finds a
    // different spelling.
    folders.insert(
        root.clone(),
        FolderSummary {
            path: root.clone(),
            name: Path::new(&root)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| root.clone()),
            parent: None,
            size: 0,
            file_count: 0,
            dir_count: 0,
            modified: None,
        },
    );

    // Iterative traversal. A directory is only opened when its depth is below
    // the requested maximum, matching WalkDir semantics.
    let mut stack: Vec<(String, usize)> = vec![(root.clone(), 0)];
    let mut visited: std::collections::HashSet<String> = std::collections::HashSet::new();
    while let Some((dir, depth)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            progress.cancelled = true;
            progress.done = true;
            let _ = progress_tx.send(progress.clone());
            return build_result(&root, started, files, folders, errors, true);
        }
        if !visited.insert(dir.clone()) {
            continue;
        }
        if is_protected_path(&dir) && dir != root {
            continue;
        }
        if depth > 0 && max_depth.map(|m| depth > m).unwrap_or(false) {
            continue;
        }
        // Record the folder itself (already inserted for the root).
        if dir != root {
            let parent = Path::new(&dir)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let parent = if parent.is_empty() {
                None
            } else {
                Some(parent)
            };
            folders.entry(dir.clone()).or_insert(FolderSummary {
                path: dir.clone(),
                name: Path::new(&dir)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| dir.clone()),
                parent,
                size: 0,
                file_count: 0,
                dir_count: 0,
                modified: None,
            });
        }

        // Do not enumerate when the depth limit has been reached.
        if max_depth.map(|m| depth >= m).unwrap_or(false) {
            continue;
        }

        let entries = match list_dir(&dir) {
            Ok(v) => v,
            Err(e) => {
                if errors.len() < 200 {
                    errors.push(format!("{}: {}", dir, e));
                }
                progress.error_count += 1;
                continue;
            }
        };

        progress.scanned_dirs += 1;
        progress.current = dir.clone();
        if progress.scanned_dirs % 500 == 0 {
            let _ = progress_tx.send(progress.clone());
        }

        for entry in entries {
            if cancel.load(Ordering::Relaxed) {
                progress.cancelled = true;
                progress.done = true;
                let _ = progress_tx.send(progress.clone());
                return build_result(&root, started, files, folders, errors, true);
            }
            let path_buf = Path::new(&dir).join(&entry.name);
            let path_str = path_buf.to_string_lossy().to_string();

            if is_protected_path(&path_str) {
                continue;
            }
            if entry.is_symlink {
                continue;
            }
            if !include_hidden && (entry.hidden || entry.name.starts_with('.')) {
                continue;
            }

            if entry.is_dir {
                if depth < max_depth.unwrap_or(usize::MAX) {
                    stack.push((path_str, depth + 1));
                }
            } else {
                let name = entry.name.clone();
                let ext = name.rsplit('.').next().unwrap_or("").to_string();
                let category = classify_extension(&name);
                let modified = entry.modified;
                files.push(FileEntry {
                    path: path_str.clone(),
                    name: name.clone(),
                    size: entry.size,
                    allocated: entry.allocated,
                    modified,
                    is_dir: false,
                    extension: ext,
                    category,
                });
                progress.scanned_files += 1;
                progress.bytes += entry.size;
                progress.current = path_str.clone();
                if progress.scanned_files % 500 == 0 {
                    let _ = progress_tx.send(progress.clone());
                }
            }
        }
    }

    // Aggregate folder sizes from files.
    for f in &files {
        let mut cur = Path::new(&f.path).parent();
        while let Some(p) = cur {
            let key = p.to_string_lossy().to_string();
            if key.is_empty() {
                break;
            }
            if let Some(folder) = folders.get_mut(&key) {
                folder.size += f.size;
                folder.file_count += 1;
            } else {
                folders.insert(
                    key.clone(),
                    FolderSummary {
                        path: key.clone(),
                        name: p
                            .file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| key.clone()),
                        parent: p.parent().map(|x| x.to_string_lossy().to_string()),
                        size: f.size,
                        file_count: 1,
                        dir_count: 0,
                        modified: None,
                    },
                );
            }
            if key == root {
                break;
            }
            cur = p.parent();
        }
    }

    // Directory counts.
    let parents: Vec<String> = folders.values().filter_map(|f| f.parent.clone()).collect();
    for parent in parents {
        if let Some(p) = folders.get_mut(&parent) {
            p.dir_count += 1;
        }
    }

    // Ensure root exists.
    folders.entry(root.clone()).or_insert(FolderSummary {
        path: root.clone(),
        name: Path::new(&root)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| root.clone()),
        parent: None,
        size: 0,
        file_count: 0,
        dir_count: 0,
        modified: None,
    });

    progress.done = true;
    progress.cancelled = false;
    let _ = progress_tx.send(progress.clone());
    build_result(&root, started, files, folders, errors, false)
}

fn build_result(
    root: &str,
    started: i64,
    files: Vec<FileEntry>,
    folders: BTreeMap<String, FolderSummary>,
    errors: Vec<String>,
    cancelled: bool,
) -> ScanResult {
    let total_files = files.len() as u64;
    let total_dirs = folders.len() as u64;
    let total_bytes = files.iter().map(|f| f.size).sum();
    let finished = Utc::now().timestamp();
    ScanResult {
        root: root.to_string(),
        started,
        finished,
        files,
        folders: folders.into_values().collect(),
        total_bytes,
        total_files,
        total_dirs,
        errors,
        cancelled,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CleanupCandidate {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub category: String,
    pub reason: String,
    pub risk: RiskLevel,
    pub selected: bool,
    pub modified: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum RiskLevel {
    Safe,
    Review,
    Risky,
}

impl RiskLevel {
    pub fn label(&self) -> &'static str {
        match self {
            RiskLevel::Safe => "Safe",
            RiskLevel::Review => "Review",
            RiskLevel::Risky => "Risky",
        }
    }
}

pub fn analyze_cleanup(scan: &ScanResult) -> Vec<CleanupCandidate> {
    let mut out = Vec::new();
    let now = Utc::now().timestamp();
    let thirty_days = 30 * 24 * 3600;
    // Candidate directories by name
    let candidate_dirs = [
        "node_modules",
        "target",
        "dist",
        "build",
        ".gradle",
        ".npm",
        ".cache",
        "Cache",
        "Caches",
        "tmp",
        "temp",
    ];
    for folder in &scan.folders {
        let name = folder.name.to_lowercase();
        if candidate_dirs.iter().any(|c| name == c.to_lowercase()) {
            let old = folder
                .modified
                .map(|m| now - m >= thirty_days)
                .unwrap_or(false);
            let (risk, selected) = if old {
                (RiskLevel::Safe, true)
            } else {
                (RiskLevel::Review, false)
            };
            out.push(CleanupCandidate {
                path: folder.path.clone(),
                name: folder.name.clone(),
                size: folder.size,
                category: "Development cache".to_string(),
                reason: "Rebuildable or cache directory.".to_string(),
                risk,
                selected,
                modified: folder.modified,
            });
        }
    }
    // Temp files and old installers/archives in Downloads
    for f in &scan.files {
        let cat = f.category.clone();
        let is_temp = matches!(cat, FileCategory::Temporary);
        let is_installer =
            f.name.to_lowercase().ends_with(".msi") || f.name.to_lowercase().ends_with(".exe");
        let in_downloads = f.path.to_lowercase().contains("downloads");
        let old = f.modified.map(|m| now - m >= thirty_days).unwrap_or(false);
        if is_temp {
            out.push(CleanupCandidate {
                path: f.path.clone(),
                name: f.name.clone(),
                size: f.size,
                category: "Temporary files".to_string(),
                reason: "Temporary file.".to_string(),
                risk: RiskLevel::Safe,
                selected: true,
                modified: f.modified,
            });
        } else if in_downloads && is_installer && old {
            out.push(CleanupCandidate {
                path: f.path.clone(),
                name: f.name.clone(),
                size: f.size,
                category: "Old installer".to_string(),
                reason: "Old installer in Downloads.".to_string(),
                risk: RiskLevel::Review,
                selected: false,
                modified: f.modified,
            });
        } else if matches!(cat, FileCategory::Archives) && in_downloads && old {
            out.push(CleanupCandidate {
                path: f.path.clone(),
                name: f.name.clone(),
                size: f.size,
                category: "Old archive".to_string(),
                reason: "Old archive in Downloads.".to_string(),
                risk: RiskLevel::Review,
                selected: false,
                modified: f.modified,
            });
        }
    }
    // Logs older than 30 days
    for f in &scan.files {
        if f.name.to_lowercase().ends_with(".log") {
            let old = f.modified.map(|m| now - m >= thirty_days).unwrap_or(false);
            if old {
                out.push(CleanupCandidate {
                    path: f.path.clone(),
                    name: f.name.clone(),
                    size: f.size,
                    category: "Old logs".to_string(),
                    reason: "Log file older than 30 days.".to_string(),
                    risk: RiskLevel::Safe,
                    selected: true,
                    modified: f.modified,
                });
            }
        }
    }
    out
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DuplicateGroup {
    pub size: u64,
    pub paths: Vec<String>,
    pub modified: Vec<Option<i64>>,
}

pub fn find_duplicates(scan: &ScanResult, cancel: &AtomicBool) -> Vec<DuplicateGroup> {
    // Empty and tiny files are common, cheap to recreate, and produce noisy
    // matches on large drives, so they are never considered duplicates.
    const MIN_DUPLICATE_SIZE: u64 = 1024;
    // A size bucket with too many files is usually a cache or generated tree,
    // not a useful duplicate set. Skip it instead of forming a huge group.
    const MAX_FILES_PER_SIZE: usize = 128;
    // Cap the number of copies in one group. Larger sets are noisy and make
    // the UI and cleanup actions unwieldy.
    const MAX_GROUP_FILES: usize = 64;
    // Bound the total number of groups returned for very large drives.
    const MAX_GROUPS: usize = 1000;

    let mut by_size: BTreeMap<u64, Vec<&FileEntry>> = BTreeMap::new();
    for f in &scan.files {
        if f.size < MIN_DUPLICATE_SIZE {
            continue;
        }
        if is_duplicate_excluded_path(&f.path) {
            continue;
        }
        by_size.entry(f.size).or_default().push(f);
    }
    let mut groups = Vec::new();
    'sizes: for (size, entries) in by_size {
        if entries.len() < 2 || entries.len() > MAX_FILES_PER_SIZE {
            continue;
        }
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        // fingerprint: size + first 64KiB
        let mut by_fp: BTreeMap<String, Vec<&FileEntry>> = BTreeMap::new();
        for e in &entries {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let fp = fingerprint(e.path.as_str(), size);
            by_fp.entry(fp).or_default().push(e);
        }
        for (_fp, cands) in by_fp {
            if cands.len() < 2 || cands.len() > MAX_GROUP_FILES {
                continue;
            }
            if cancel.load(Ordering::Relaxed) {
                break 'sizes;
            }
            // Verify byte-by-byte and form maximal disjoint groups of identical
            // content. Filename or size alone is never enough.
            let mut used = vec![false; cands.len()];
            for i in 0..cands.len() {
                if used[i] || cancel.load(Ordering::Relaxed) {
                    continue;
                }
                let mut group_indices = vec![i];
                for j in (i + 1)..cands.len() {
                    if used[j] {
                        continue;
                    }
                    if group_indices.len() >= MAX_GROUP_FILES {
                        break;
                    }
                    if bytes_equal(cands[i].path.as_str(), cands[j].path.as_str()) {
                        group_indices.push(j);
                    }
                }
                if group_indices.len() < 2 {
                    continue;
                }
                for idx in &group_indices {
                    used[*idx] = true;
                }
                groups.push(DuplicateGroup {
                    size,
                    paths: group_indices
                        .iter()
                        .map(|idx| cands[*idx].path.clone())
                        .collect(),
                    modified: group_indices
                        .iter()
                        .map(|idx| cands[*idx].modified)
                        .collect(),
                });
                if groups.len() >= MAX_GROUPS {
                    break 'sizes;
                }
            }
        }
    }
    groups
}

fn fingerprint(path: &str, size: u64) -> String {
    let mut hasher = Sha256::new();
    hasher.update(size.to_le_bytes());
    if let Ok(mut f) = fs::File::open(path) {
        use std::io::Read;
        let mut buf = vec![0u8; 64 * 1024];
        if let Ok(n) = f.read(&mut buf) {
            hasher.update(&buf[..n]);
        }
    }
    format!("{:x}", hasher.finalize())
}

fn bytes_equal(a: &str, b: &str) -> bool {
    use std::io::Read;
    let mut fa = match fs::File::open(a) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut fb = match fs::File::open(b) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut ba = vec![0u8; 1024 * 1024];
    let mut bb = vec![0u8; 1024 * 1024];
    loop {
        let na = fa.read(&mut ba).unwrap_or(0);
        let nb = fb.read(&mut bb).unwrap_or(0);
        if na != nb {
            return false;
        }
        if na == 0 {
            return true;
        }
        if ba[..na] != bb[..na] {
            return false;
        }
    }
}

fn is_duplicate_excluded_path(path: &str) -> bool {
    if is_protected_path(path) {
        return true;
    }
    let p = path.to_lowercase().replace('/', "\\");
    let excluded = [
        "\\.git\\",
        "\\node_modules\\",
        "\\target\\",
        "\\vendor\\",
        "\\packages\\",
        "\\library\\",
        "\\windowsapps\\",
    ];
    excluded.iter().any(|s| p.contains(s))
}

pub fn is_protected_path(path: &str) -> bool {
    // Normalise separators so the same check works on Windows and Unix paths.
    let p = path.to_lowercase().replace('/', "\\");
    let protected = [
        "\\windows\\",
        "\\program files",
        "\\programdata\\",
        "\\system32\\",
        "\\$recycle.bin",
        "system volume information",
        "\\proc\\",
        "\\sys\\",
        "\\dev\\",
        "\\boot\\",
    ];
    if protected.iter().any(|s| p.contains(s)) {
        return true;
    }
    // Exact system roots.
    if p == "c:\\windows" || p == "\\proc" || p == "\\sys" || p == "\\dev" || p == "\\boot" {
        return true;
    }
    // Protected system files at the volume root.
    let name = std::path::Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(
        name.as_str(),
        "pagefile.sys" | "hiberfil.sys" | "swapfile.sys"
    )
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CleanResult {
    pub moved: usize,
    pub failed: usize,
    pub freed_bytes: u64,
    pub errors: Vec<String>,
}

pub fn delete_to_recycle(paths: &[String]) -> CleanResult {
    let mut moved = 0usize;
    let mut failed = 0usize;
    let mut freed = 0u64;
    let mut errors = Vec::new();
    for p in paths {
        let size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        match trash::delete(p) {
            Ok(()) => {
                moved += 1;
                freed += size;
            }
            Err(e) => {
                failed += 1;
                if errors.len() < 200 {
                    errors.push(format!("{}: {}", p, e));
                }
            }
        }
    }
    CleanResult {
        moved,
        failed,
        freed_bytes: freed,
        errors,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub timestamp: i64,
    pub items: usize,
    pub freed_bytes: u64,
    pub status: String,
    pub failed: usize,
}

pub fn format_bytes(n: u64) -> String {
    format::bytes(n)
}

pub fn search_files(
    root: &str,
    query: &str,
    cancel: &AtomicBool,
    tx: std::sync::mpsc::Sender<Vec<FileEntry>>,
) {
    let scan_root = normalize_scan_root(root);
    let root = scan_root.as_str();
    let q = query.to_lowercase();
    let ext_mode = q.starts_with('.');
    let mut batch = Vec::new();
    let walker = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            let path_str = e.path().to_string_lossy().to_string();
            if is_protected_path(&path_str) {
                return e.depth() == 0;
            }
            true
        });
    for raw in walker {
        if cancel.load(Ordering::Relaxed) {
            if !batch.is_empty() {
                let _ = tx.send(std::mem::take(&mut batch));
            }
            return;
        }
        let entry = match raw {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = entry.path();
        let path_str = path.to_string_lossy().to_string();
        if is_protected_path(&path_str) && entry.depth() > 0 {
            continue;
        }
        let meta = match fs::symlink_metadata(path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let name_l = name.to_lowercase();
        let matches = if ext_mode {
            name_l.ends_with(&q)
        } else {
            name_l.contains(&q)
        };
        if !matches {
            continue;
        }
        let size = meta.len();
        let ext = name.rsplit('.').next().unwrap_or("").to_string();
        let category = classify_extension(&name);
        let allocated = allocated_size(size);
        let modified = modified_ts(&meta);
        batch.push(FileEntry {
            path: path_str,
            name,
            size,
            allocated,
            modified,
            is_dir: false,
            extension: ext,
            category,
        });
        if batch.len() >= 256 && tx.send(std::mem::take(&mut batch)).is_err() {
            return;
        }
    }
    if !batch.is_empty() {
        let _ = tx.send(batch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "deryxen_disk_lookup_test_{}_{}",
            name,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn classify_extensions() {
        assert_eq!(classify_extension("a.exe"), FileCategory::Applications);
        assert_eq!(classify_extension("doc.PDF"), FileCategory::Documents);
        assert_eq!(classify_extension("pic.png"), FileCategory::Images);
        assert_eq!(classify_extension("movie.MP4"), FileCategory::Videos);
        assert_eq!(classify_extension("song.mp3"), FileCategory::Audio);
        assert_eq!(classify_extension("arc.zip"), FileCategory::Archives);
        assert_eq!(classify_extension("disk.iso"), FileCategory::DiskImages);
        assert_eq!(classify_extension("scratch.tmp"), FileCategory::Temporary);
        assert_eq!(classify_extension("main.rs"), FileCategory::Code);
        assert_eq!(classify_extension("data.db"), FileCategory::Data);
        assert_eq!(classify_extension("noext"), FileCategory::Other);
    }

    #[test]
    fn scan_respects_hidden_and_depth() {
        let root = temp_dir("hidden_depth");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("visible.txt"), b"v").unwrap();
        fs::write(root.join(".hidden"), b"h").unwrap();
        fs::create_dir_all(root.join(".hiddendir")).unwrap();
        fs::write(root.join(".hiddendir").join("inside.txt"), b"i").unwrap();
        fs::create_dir_all(root.join("sub").join("deep")).unwrap();
        fs::write(root.join("sub").join("deep").join("file.txt"), b"d").unwrap();

        let cancel = AtomicBool::new(false);
        let (tx, _rx) = std::sync::mpsc::channel();
        let res = scan_path(&root.to_string_lossy(), None, false, &cancel, tx.clone());
        let names: Vec<&str> = res.files.iter().map(|f| f.name.as_str()).collect();
        assert!(names.contains(&"visible.txt"));
        assert!(!names.contains(&".hidden"));
        assert!(!names.contains(&"inside.txt"));
        assert!(names.contains(&"file.txt"));

        let (tx, _rx) = std::sync::mpsc::channel();
        let res = scan_path(&root.to_string_lossy(), None, true, &cancel, tx);
        let names: Vec<&str> = res.files.iter().map(|f| f.name.as_str()).collect();
        assert!(names.contains(&".hidden"));
        assert!(names.contains(&"inside.txt"));

        // depth limits
        let (tx, _rx) = std::sync::mpsc::channel();
        let res = scan_path(&root.to_string_lossy(), Some(1), true, &cancel, tx);
        let names: Vec<&str> = res.files.iter().map(|f| f.name.as_str()).collect();
        assert!(!names.contains(&"file.txt"));
        assert!(!names.contains(&"inside.txt"));

        let (tx, _rx) = std::sync::mpsc::channel();
        let res = scan_path(&root.to_string_lossy(), Some(3), true, &cancel, tx);
        let names: Vec<&str> = res.files.iter().map(|f| f.name.as_str()).collect();
        assert!(names.contains(&"file.txt"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_excludes_protected_locations() {
        let root = temp_dir("protected");
        let win = root.join("Windows").join("System32");
        fs::create_dir_all(&win).unwrap();
        fs::write(win.join("kernel32.dll"), b"x").unwrap();
        fs::write(root.join("safe.txt"), b"y").unwrap();
        let cancel = AtomicBool::new(false);
        let (tx, _rx) = std::sync::mpsc::channel();
        let res = scan_path(&root.to_string_lossy(), None, true, &cancel, tx);
        let names: Vec<&str> = res.files.iter().map(|f| f.name.as_str()).collect();
        assert!(names.contains(&"safe.txt"));
        assert!(!names.contains(&"kernel32.dll"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_cancelled() {
        let root = temp_dir("cancel");
        fs::write(root.join("a.txt"), b"a").unwrap();
        let cancel = AtomicBool::new(true);
        let (tx, _rx) = std::sync::mpsc::channel();
        let res = scan_path(&root.to_string_lossy(), None, true, &cancel, tx);
        assert!(res.cancelled);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cleanup_analysis_finds_candidates() {
        let root = temp_dir("cleanup");
        let nm = root.join("node_modules");
        fs::create_dir_all(&nm).unwrap();
        fs::write(nm.join("pkg.js"), b"x").unwrap();
        fs::write(root.join("scratch.tmp"), b"tmp").unwrap();
        fs::write(root.join("old.log"), b"log").unwrap();
        if let Ok(f) = fs::OpenOptions::new()
            .write(true)
            .open(root.join("old.log"))
        {
            let old = std::time::SystemTime::now() - std::time::Duration::from_secs(31 * 24 * 3600);
            let _ = f.set_modified(old);
        }
        let cancel = AtomicBool::new(false);
        let (tx, _rx) = std::sync::mpsc::channel();
        let scan = scan_path(&root.to_string_lossy(), None, true, &cancel, tx);
        let cands = analyze_cleanup(&scan);
        let categories: Vec<&str> = cands.iter().map(|c| c.category.as_str()).collect();
        assert!(categories.contains(&"Development cache"));
        assert!(categories.contains(&"Temporary files"));
        assert!(categories.contains(&"Old logs"));
        // temp file should be auto-selected
        let tmp = cands.iter().find(|c| c.name == "scratch.tmp").unwrap();
        assert!(tmp.selected);
        assert_eq!(tmp.risk, RiskLevel::Safe);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn duplicate_detection_groups_identical_files() {
        let root = temp_dir("dup");
        let data = vec![42u8; 1024 * 1024 + 17];
        fs::write(root.join("a.bin"), &data).unwrap();
        fs::write(root.join("b.bin"), &data).unwrap();
        // different content, same size-ish? make different size to avoid
        fs::write(root.join("c.bin"), vec![7u8; 1024 * 1024 + 17]).unwrap();
        let cancel = AtomicBool::new(false);
        let (tx, _rx) = std::sync::mpsc::channel();
        let scan = scan_path(&root.to_string_lossy(), None, true, &cancel, tx);
        let groups = find_duplicates(&scan, &cancel);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].paths.len(), 2);
        assert!(groups[0].paths.iter().any(|p| p.ends_with("a.bin")));
        assert!(groups[0].paths.iter().any(|p| p.ends_with("b.bin")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn duplicate_detection_rejects_partial_match() {
        let root = temp_dir("duppartial");
        let mut data = vec![1u8; 1024 * 1024 + 17];
        fs::write(root.join("a.bin"), &data).unwrap();
        data[1024 * 1024] = 2;
        fs::write(root.join("b.bin"), &data).unwrap();
        let cancel = AtomicBool::new(false);
        let (tx, _rx) = std::sync::mpsc::channel();
        let scan = scan_path(&root.to_string_lossy(), None, true, &cancel, tx);
        let groups = find_duplicates(&scan, &cancel);
        assert!(groups.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn duplicate_detection_skips_protected() {
        let root = temp_dir("dupprot");
        let data = vec![9u8; 1024 * 1024 + 5];
        let win = root.join("Windows");
        fs::create_dir_all(&win).unwrap();
        fs::write(win.join("a.bin"), &data).unwrap();
        fs::write(root.join("b.bin"), &data).unwrap();
        let cancel = AtomicBool::new(false);
        let (tx, _rx) = std::sync::mpsc::channel();
        let scan = scan_path(&root.to_string_lossy(), None, true, &cancel, tx);
        let groups = find_duplicates(&scan, &cancel);
        // protected copy excluded, so no group
        assert!(groups.is_empty());
        let _ = fs::remove_dir_all(&root);
    }
}

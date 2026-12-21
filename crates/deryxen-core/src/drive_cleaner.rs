//! Drive Cleaner backend: safety guards, scanner types, and read-only scanning helpers.
//!
//! This module is the Rust equivalent of the defensive filesystem handling required
//! by the Roomy reference. Filesystem mutation is intentionally separate and will
//! be added in later phases.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafetyClass {
    Safe,
    Review,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanItem {
    pub id: String,
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub safety: SafetyClass,
    pub category: String,
    pub warning: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanCategory {
    pub id: String,
    pub name: String,
    pub description: String,
    pub safety: SafetyClass,
    pub items: Vec<CleanItem>,
    pub total_size: u64,
    pub total_count: usize,
    pub warnings: Vec<String>,
}

impl CleanCategory {
    pub fn from_items(
        id: impl Into<String>,
        name: impl Into<String>,
        description: impl Into<String>,
        safety: SafetyClass,
        items: Vec<CleanItem>,
        warnings: Vec<String>,
    ) -> Self {
        let total_size = items.iter().map(|i| i.size).sum();
        let total_count = items.len();
        Self {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            safety,
            items,
            total_size,
            total_count,
            warnings,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ScanOptions {
    pub cancel: Option<Arc<AtomicBool>>,
    pub max_depth: usize,
}

impl ScanOptions {
    pub fn new() -> Self {
        Self {
            cancel: None,
            max_depth: 8,
        }
    }

    pub fn cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    }
}

#[derive(Clone, Debug, Default)]
pub struct ScanResult {
    pub categories: Vec<CleanCategory>,
    pub total_size: u64,
    pub total_count: usize,
    pub cancelled: bool,
    pub errors: Vec<String>,
}

pub fn is_protected_path(path: &Path) -> bool {
    if !path.is_absolute() {
        return true;
    }

    // Drive and filesystem roots must never be touched.
    if path.parent().is_none() {
        return true;
    }

    let normalized = normalize_lexical(path);
    if normalized.is_none() {
        return true;
    }
    let normalized = normalized.unwrap();

    let protected_roots = protected_roots();
    for root in &protected_roots {
        if path_is_under(&normalized, root) {
            return true;
        }
    }

    // Protect the running application's own files.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if path_is_under(
                &normalized,
                &normalize_lexical(dir).unwrap_or_else(|| dir.to_path_buf()),
            ) {
                return true;
            }
        }
    }

    false
}

#[allow(clippy::all)]
pub fn validate_target(path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("target path must be absolute".to_string());
    }

    for component in path.components() {
        match component {
            Component::ParentDir => return Err("path traversal is not allowed".to_string()),
            Component::CurDir => return Err("relative path components are not allowed".to_string()),
            Component::Normal(_) | Component::RootDir | Component::Prefix(_) => {}
        }
    }

    if is_protected_path(path) {
        return Err("target path is protected".to_string());
    }

    let metadata =
        fs::symlink_metadata(path).map_err(|e| format!("cannot read target metadata: {e}"))?;
    if metadata.file_type().is_symlink() {
        return Err("symbolic links are not allowed".to_string());
    }

    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
        if (metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return Err("junctions and reparse points are not allowed".to_string());
        }
    }

    Ok(())
}

pub fn revalidate_before_delete(path: &Path) -> Result<(), String> {
    validate_target(path)
}

fn normalize_lexical(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir => out.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => return None,
            Component::Normal(part) => out.push(part),
        }
    }
    Some(out)
}

fn path_is_under(path: &Path, root: &Path) -> bool {
    let path_components: Vec<_> = path.components().collect();
    let root_components: Vec<_> = root.components().collect();
    if root_components.len() > path_components.len() {
        return false;
    }
    path_components
        .iter()
        .zip(root_components.iter())
        .all(|(a, b)| a == b)
}

fn protected_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();

    #[cfg(windows)]
    {
        roots.push(PathBuf::from(r"C:\Windows"));
        roots.push(PathBuf::from(r"C:\Program Files"));
        roots.push(PathBuf::from(r"C:\Program Files (x86)"));
        roots.push(PathBuf::from(r"C:\ProgramData"));
    }

    // User profile root and common user folders.
    if let Some(home) = dirs::home_dir() {
        roots.push(home.clone());
        for name in [
            "Desktop",
            "Documents",
            "Pictures",
            "Videos",
            "Music",
            "Downloads",
        ] {
            roots.push(home.join(name));
        }
    }

    // Common roots on all platforms for tests.
    roots.push(PathBuf::from("/"));
    roots
}

pub fn walk_files(root: &Path, options: &ScanOptions) -> Vec<PathBuf> {
    let mut result = Vec::new();
    if !root.exists() || options.cancelled() {
        return result;
    }
    walk_files_inner(root, 0, options, &mut result);
    result
}

#[allow(clippy::all)]
fn walk_files_inner(root: &Path, depth: usize, options: &ScanOptions, out: &mut Vec<PathBuf>) {
    if options.cancelled() || depth > options.max_depth {
        return;
    }

    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        if options.cancelled() {
            return;
        }
        let path = entry.path();

        // Never follow links or reparse points.
        if let Ok(meta) = fs::symlink_metadata(&path) {
            if meta.file_type().is_symlink() {
                continue;
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
                if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
                    continue;
                }
            }
            if meta.is_dir() {
                walk_files_inner(&path, depth + 1, options, out);
            } else if meta.is_file() {
                out.push(path);
            }
        }
    }
}

pub fn file_size(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

pub fn modified_time(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}

pub fn is_older_than(path: &Path, age: Duration) -> bool {
    modified_time(path)
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|elapsed| elapsed >= age)
}

pub fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            extensions
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(ext))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;

    #[test]
    fn protected_roots_are_detected() {
        #[cfg(windows)]
        assert!(is_protected_path(Path::new(r"C:\Windows\System32\foo.dll")));
        assert!(is_protected_path(Path::new("/etc/passwd")));
    }

    #[test]
    fn path_traversal_is_rejected() {
        assert!(validate_target(Path::new("/tmp/../etc/passwd")).is_err());
    }

    #[test]
    fn relative_paths_are_rejected() {
        assert!(validate_target(Path::new("foo/bar.txt")).is_err());
    }

    #[test]
    fn walk_skips_symlinks() {
        let dir = std::env::temp_dir().join(format!("dc-walk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.txt");
        File::create(&file).unwrap().write_all(b"x").unwrap();

        #[cfg(unix)]
        {
            let link = dir.join("link.txt");
            let _ = std::os::unix::fs::symlink(&file, &link);
        }

        let files = walk_files(&dir, &ScanOptions::new());
        assert_eq!(files.len(), 1);
        assert!(files[0].ends_with("a.txt"));

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn installer_extension_filter_works() {
        assert!(has_extension(Path::new("setup.msi"), &["msi", "exe"]));
        assert!(!has_extension(Path::new("notes.txt"), &["msi", "exe"]));
    }
}

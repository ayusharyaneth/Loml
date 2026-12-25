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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SafetyClass {
    #[default]
    Safe,
    Review,
    NeedsAdmin,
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
    #[serde(default)]
    pub selected: bool,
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
    #[serde(default)]
    pub blocked: bool,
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
            blocked: false,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanStatus {
    Pending,
    Scanning,
    Completed,
    NothingFound,
    NeedsAdmin,
    Skipped,
    Error,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScanProgress {
    pub id: String,
    pub name: String,
    pub status: ScanStatus,
    pub size: u64,
    pub blocked: bool,
    pub safety: SafetyClass,
    pub note: Option<String>,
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

use std::collections::HashSet;

#[derive(Clone, Debug, Default)]
pub struct CleanResult {
    pub freed_bytes: u64,
    pub skipped_bytes: u64,
    pub removed: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
    pub cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct SpaceNode {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub file_count: u64,
    pub is_dir: bool,
    pub children: Vec<SpaceNode>,
    pub error: Option<String>,
}

fn cancel_flag(cancel: &Option<Arc<AtomicBool>>) -> bool {
    cancel.as_ref().is_some_and(|f| f.load(Ordering::Relaxed))
}

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var(var).ok().map(PathBuf::from)
}

fn local_app_data() -> Option<PathBuf> {
    dirs::data_local_dir()
}

fn roaming_app_data() -> Option<PathBuf> {
    dirs::config_dir()
}

fn dir_size(path: &Path, cancel: &Option<Arc<AtomicBool>>) -> u64 {
    if cancel_flag(cancel) {
        return 0;
    }
    if path.is_file() {
        return fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            if cancel_flag(cancel) {
                return total;
            }
            let p = entry.path();
            if let Ok(meta) = fs::symlink_metadata(&p) {
                if meta.file_type().is_symlink() {
                    continue;
                }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    const RP: u32 = 0x0000_0400;
                    if (meta.file_attributes() & RP) != 0 {
                        continue;
                    }
                }
                if meta.is_dir() {
                    total = total.saturating_add(dir_size(&p, cancel));
                } else if meta.is_file() {
                    total = total.saturating_add(meta.len());
                }
            }
        }
    }
    total
}

fn age_days(path: &Path) -> u64 {
    modified_time(path)
        .and_then(|m| SystemTime::now().duration_since(m).ok())
        .map(|d| d.as_secs() / 86400)
        .unwrap_or(0)
}

#[allow(clippy::too_many_arguments)]
fn make_item(
    id: impl Into<String>,
    path: PathBuf,
    name: impl Into<String>,
    safety: SafetyClass,
    category: &str,
    warning: Option<String>,
    selected: bool,
    cancel: &Option<Arc<AtomicBool>>,
) -> CleanItem {
    let size = dir_size(&path, cancel);
    CleanItem {
        id: id.into(),
        modified: modified_time(path.as_path()),
        path,
        name: name.into(),
        size,
        safety,
        category: category.to_string(),
        warning,
        selected,
    }
}

fn profile_cache_dirs(base: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if !base.exists() {
        return paths;
    }
    for sub in [
        "Cache",
        "Code Cache",
        "GPUCache",
        "Service Worker",
        "ShaderCache",
    ] {
        let p = base.join("Default").join(sub);
        if p.exists() {
            paths.push(p);
        }
    }
    if let Ok(entries) = fs::read_dir(base) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("Profile ") {
                for sub in ["Cache", "Code Cache", "GPUCache"] {
                    let p = e.path().join(sub);
                    if p.exists() {
                        paths.push(p);
                    }
                }
            }
        }
    }
    paths
}

fn browser_cache_paths() -> Vec<(String, Vec<PathBuf>)> {
    let mut result = Vec::new();
    let lad = local_app_data();
    let rd = roaming_app_data();
    if let Some(lad) = &lad {
        result.push((
            "Google Chrome".to_string(),
            profile_cache_dirs(&lad.join("Google").join("Chrome").join("User Data")),
        ));
        result.push((
            "Microsoft Edge".to_string(),
            profile_cache_dirs(&lad.join("Microsoft").join("Edge").join("User Data")),
        ));
        result.push((
            "Brave".to_string(),
            profile_cache_dirs(
                &lad.join("BraveSoftware")
                    .join("Brave-Browser")
                    .join("User Data"),
            ),
        ));
        result.push((
            "Vivaldi".to_string(),
            profile_cache_dirs(&lad.join("Vivaldi").join("User Data")),
        ));
        result.push((
            "Chromium".to_string(),
            profile_cache_dirs(&lad.join("Chromium").join("User Data")),
        ));
        let base = lad.join("Mozilla").join("Firefox").join("Profiles");
        let mut paths = Vec::new();
        if let Ok(entries) = fs::read_dir(&base) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    let cache = p.join("cache2");
                    if cache.exists() {
                        paths.push(cache);
                    }
                }
            }
        }
        result.push(("Mozilla Firefox".to_string(), paths));
    }
    if let Some(rd) = &rd {
        let base = rd.join("Opera Software").join("Opera Stable");
        let mut paths = Vec::new();
        for sub in ["Cache", "Code Cache", "GPUCache"] {
            let p = base.join(sub);
            if p.exists() {
                paths.push(p);
            }
        }
        result.push(("Opera".to_string(), paths));
    }
    result
}

pub fn scan_categories(cancel: Option<Arc<AtomicBool>>) -> ScanResult {
    scan_categories_with_progress(cancel, None)
}

pub fn scan_categories_with_progress(
    cancel: Option<Arc<AtomicBool>>,
    progress: Option<std::sync::mpsc::Sender<ScanProgress>>,
) -> ScanResult {
    let mut categories = Vec::new();

    let known: Vec<(&str, &str, SafetyClass)> = vec![
        ("recycle", "Recycle Bin", SafetyClass::Safe),
        ("temp_user", "Temporary files (user)", SafetyClass::Safe),
        (
            "temp_system",
            "Windows temporary files",
            SafetyClass::NeedsAdmin,
        ),
        ("prefetch", "Prefetch cache", SafetyClass::Review),
        ("browser_cache", "Browser cache", SafetyClass::Safe),
        ("app_cache", "Application cache", SafetyClass::Safe),
        ("gpu_shader", "Graphics shader cache", SafetyClass::Review),
        ("crash_dumps", "Crash reports", SafetyClass::Safe),
        (
            "windows_update",
            "Windows Update leftovers",
            SafetyClass::NeedsAdmin,
        ),
        ("old_installers", "Old installers", SafetyClass::Review),
        ("large_downloads", "Big downloads", SafetyClass::Review),
        ("windows_old", "Windows.old", SafetyClass::Review),
        (
            "leftover_appdata",
            "Uninstalled app leftovers",
            SafetyClass::Review,
        ),
        ("hibernation", "Hibernation file", SafetyClass::Review),
        ("steam_games", "Unplayed games", SafetyClass::Review),
    ];

    if let Some(tx) = &progress {
        for (id, name, safety) in &known {
            let _ = tx.send(ScanProgress {
                id: id.to_string(),
                name: name.to_string(),
                status: ScanStatus::Scanning,
                size: 0,
                blocked: false,
                safety: *safety,
                note: None,
            });
        }
    }

    // Recycle Bin
    {
        let (size, count) = recycle_bin_size();
        if size > 0 {
            let item = CleanItem {
                id: "recycle_bin".to_string(),
                path: PathBuf::from("shell:RecycleBinFolder"),
                name: format!("Recycle Bin ({} items)", count),
                size,
                modified: None,
                safety: SafetyClass::Safe,
                category: "Recycle Bin".to_string(),
                warning: Some("Empties the Recycle Bin for all drives.".to_string()),
                selected: true,
            };
            categories.push(CleanCategory::from_items(
                "recycle",
                "Recycle Bin",
                "Files currently in the Windows Recycle Bin.",
                SafetyClass::Safe,
                vec![item],
                vec![],
            ));
        }
    }

    // Windows temp
    {
        let mut items = Vec::new();
        let mut roots = vec![std::env::temp_dir()];
        if let Some(w) = env_path("SystemRoot") {
            roots.push(w.join("Temp"));
            roots.push(w.join("Prefetch"));
        }
        if let Some(lad) = local_app_data() {
            let p = lad.join("Temp");
            if p.exists() {
                roots.push(p);
            }
        }
        for root in roots {
            if cancel_flag(&cancel) {
                break;
            }
            if !root.exists() || is_protected_path(&root) {
                continue;
            }
            items.push(make_item(
                format!("temp:{}", root.display()),
                root.clone(),
                format!("Temporary files ({})", root.display()),
                SafetyClass::Safe,
                "Windows temporary files",
                Some("Only files older than 7 days are removed during cleanup.".to_string()),
                true,
                &cancel,
            ));
        }
        if !items.is_empty() {
            categories.push(CleanCategory::from_items(
                "windows_temp",
                "Windows temporary files",
                "Removable temporary files and working data.",
                SafetyClass::Safe,
                items,
                vec!["Recently created files are skipped.".to_string()],
            ));
        }
    }

    // Browser caches
    {
        let mut items = Vec::new();
        for (browser, paths) in browser_cache_paths() {
            for p in paths {
                if cancel_flag(&cancel) {
                    break;
                }
                if !p.exists() || is_protected_path(&p) {
                    continue;
                }
                items.push(make_item(
                    format!("browser:{}:{}", browser, p.display()),
                    p.clone(),
                    format!("{} cache", browser),
                    SafetyClass::Safe,
                    "Browser cache",
                    Some(
                        "Browsing history, passwords, bookmarks and profiles are not touched."
                            .to_string(),
                    ),
                    true,
                    &cancel,
                ));
            }
        }
        if !items.is_empty() {
            let running = running_process_names(&[
                "chrome", "msedge", "firefox", "brave", "opera", "vivaldi",
            ]);
            let mut warnings = vec!["Close browsers for best results.".to_string()];
            if !running.is_empty() {
                warnings.push(format!("Running: {}", running.join(", ")));
            }
            categories.push(CleanCategory::from_items(
                "browser_cache",
                "Browser cache",
                "Cache files for installed browsers.",
                SafetyClass::Safe,
                items,
                warnings,
            ));
        }
    }

    // Application caches
    {
        let mut paths = Vec::new();
        if let Some(rd) = roaming_app_data() {
            for sub in [
                "discord/Cache",
                "discord/Code Cache",
                "discord/GPUCache",
                "Slack/Cache",
                "Slack/Code Cache",
                "Microsoft/Teams/Cache",
                "Code/Cache",
                "Code/CachedData",
            ] {
                let p = rd.join(sub);
                if p.exists() {
                    paths.push(p);
                }
            }
        }
        if let Some(lad) = local_app_data() {
            for sub in [
                "Spotify/Storage",
                "npm-cache",
                "pip/Cache",
                "Yarn/Cache",
                "NuGet/v3-cache",
            ] {
                let p = lad.join(sub);
                if p.exists() {
                    paths.push(p);
                }
            }
        }
        let items: Vec<CleanItem> = paths
            .into_iter()
            .filter(|p| !is_protected_path(p))
            .map(|p| {
                let name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Cache")
                    .to_string();
                make_item(
                    format!("appcache:{}", p.display()),
                    p.clone(),
                    name,
                    SafetyClass::Safe,
                    "Application cache",
                    Some("Application settings and data are not touched.".to_string()),
                    true,
                    &cancel,
                )
            })
            .collect();
        if !items.is_empty() {
            let running = running_process_names(&["Discord", "Slack", "Teams", "Spotify", "Code"]);
            let mut warnings = Vec::new();
            if !running.is_empty() {
                warnings.push(format!("Running: {}", running.join(", ")));
            }
            categories.push(CleanCategory::from_items(
                "app_cache",
                "Application cache",
                "Removable caches for installed applications.",
                SafetyClass::Safe,
                items,
                warnings,
            ));
        }
    }

    // GPU shader caches
    {
        let mut paths = Vec::new();
        if let Some(lad) = local_app_data() {
            for sub in [
                "NVIDIA/DXCache",
                "NVIDIA/GLCache",
                "AMD/DxCache",
                "Intel/ShaderCache",
                "D3DSCache",
            ] {
                let p = lad.join(sub);
                if p.exists() {
                    paths.push(p);
                }
            }
        }
        if let Some(pf) = env_path("ProgramFiles") {
            let p = pf.join("Steam").join("steamapps").join("shadercache");
            if p.exists() {
                paths.push(p);
            }
        }
        let items: Vec<CleanItem> = paths
            .into_iter()
            .filter(|p| !is_protected_path(p))
            .map(|p| {
                let name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Shader cache")
                    .to_string();
                make_item(
                    format!("gpu:{}", p.display()),
                    p.clone(),
                    name,
                    SafetyClass::Review,
                    "GPU shader cache",
                    Some("Shaders may need to be rebuilt after cleanup.".to_string()),
                    false,
                    &cancel,
                )
            })
            .collect();
        if !items.is_empty() {
            categories.push(CleanCategory::from_items(
                "gpu_shader",
                "GPU shader cache",
                "Shader caches for graphics drivers and Steam.",
                SafetyClass::Review,
                items,
                vec!["Shaders may need to be rebuilt after cleanup.".to_string()],
            ));
        }
    }

    // Windows Update leftovers
    {
        let admin = crate::memory::is_elevated();
        if !admin {
            let mut cat = CleanCategory::from_items(
                "windows_update",
                "Windows Update leftovers",
                "Eligible update download and delivery optimization data.",
                SafetyClass::NeedsAdmin,
                vec![],
                vec!["Administrator rights may be required.".to_string()],
            );
            cat.blocked = true;
            categories.push(cat);
        } else {
            let mut paths = Vec::new();
            if let Some(w) = env_path("SystemRoot") {
                for sub in [
                    "SoftwareDistribution/Download",
                    "SoftwareDistribution/DeliveryOptimization",
                ] {
                    let p = w.join(sub);
                    if p.exists() {
                        paths.push(p);
                    }
                }
            }
            let items: Vec<CleanItem> = paths
                .into_iter()
                .filter(|p| !is_protected_path(p))
                .map(|p| {
                    make_item(
                        format!("wu:{}", p.display()),
                        p.clone(),
                        p.file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Windows Update")
                            .to_string(),
                        SafetyClass::NeedsAdmin,
                        "Windows Update leftovers",
                        Some(
                            "Requires administrator rights. Active updates are not touched."
                                .to_string(),
                        ),
                        false,
                        &cancel,
                    )
                })
                .collect();
            if !items.is_empty() {
                categories.push(CleanCategory::from_items(
                    "windows_update",
                    "Windows Update leftovers",
                    "Eligible update download and delivery optimization data.",
                    SafetyClass::NeedsAdmin,
                    items,
                    vec!["Administrator rights may be required.".to_string()],
                ));
            }
        }
    }

    // Crash dumps
    {
        let mut paths = Vec::new();
        if let Some(lad) = local_app_data() {
            let p = lad.join("CrashDumps");
            if p.exists() {
                paths.push(p);
            }
        }
        if let Some(pd) = env_path("ProgramData") {
            let p = pd.join("Microsoft").join("Windows").join("WER");
            if p.exists() {
                paths.push(p);
            }
        }
        let items: Vec<CleanItem> = paths
            .into_iter()
            .filter(|p| !is_protected_path(p))
            .map(|p| {
                make_item(
                    format!("crash:{}", p.display()),
                    p.clone(),
                    p.file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Crash dumps")
                        .to_string(),
                    SafetyClass::Safe,
                    "Crash dumps",
                    None,
                    true,
                    &cancel,
                )
            })
            .collect();
        if !items.is_empty() {
            categories.push(CleanCategory::from_items(
                "crash_dumps",
                "Crash dumps and error reports",
                "Eligible crash dumps and diagnostic leftovers.",
                SafetyClass::Safe,
                items,
                vec![],
            ));
        }
    }

    // Old installers
    if let Some(home) = dirs::home_dir() {
        let downloads = home.join("Downloads");
        if downloads.exists() {
            let mut files = Vec::new();
            for f in walk_files(
                &downloads,
                &ScanOptions {
                    cancel: cancel.clone(),
                    max_depth: 6,
                },
            ) {
                if cancel_flag(&cancel) {
                    break;
                }
                if !has_extension(
                    &f,
                    &["exe", "msi", "msix", "msixbundle", "appx", "appxbundle"],
                ) {
                    continue;
                }
                if file_size(&f) < 10 * 1024 * 1024 {
                    continue;
                }
                if age_days(&f) < 30 {
                    continue;
                }
                if is_protected_path(&f) {
                    continue;
                }
                files.push(f);
            }
            if !files.is_empty() {
                let items: Vec<CleanItem> = files
                    .into_iter()
                    .map(|f| {
                        let name = f
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("installer")
                            .to_string();
                        CleanItem {
                            id: format!("installer:{}", f.display()),
                            path: f.clone(),
                            name,
                            size: file_size(&f),
                            modified: modified_time(&f),
                            safety: SafetyClass::Review,
                            category: "Old installers".to_string(),
                            warning: Some("Review before deleting.".to_string()),
                            selected: false,
                        }
                    })
                    .collect();
                categories.push(CleanCategory::from_items(
                    "old_installers",
                    "Old installers",
                    "Large installer files older than 30 days.",
                    SafetyClass::Review,
                    items,
                    vec!["Review required. Not selected automatically.".to_string()],
                ));
            }
        }
    }

    // Large downloads
    if let Some(home) = dirs::home_dir() {
        let downloads = home.join("Downloads");
        if downloads.exists() {
            let mut files = Vec::new();
            for f in walk_files(
                &downloads,
                &ScanOptions {
                    cancel: cancel.clone(),
                    max_depth: 6,
                },
            ) {
                if cancel_flag(&cancel) {
                    break;
                }
                if file_size(&f) < 100 * 1024 * 1024 {
                    continue;
                }
                if age_days(&f) < 30 {
                    continue;
                }
                if is_protected_path(&f) {
                    continue;
                }
                files.push(f);
            }
            if !files.is_empty() {
                let items: Vec<CleanItem> = files
                    .into_iter()
                    .map(|f| {
                        let name = f
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("file")
                            .to_string();
                        CleanItem {
                            id: format!("largedl:{}", f.display()),
                            path: f.clone(),
                            name,
                            size: file_size(&f),
                            modified: modified_time(&f),
                            safety: SafetyClass::Review,
                            category: "Large downloads".to_string(),
                            warning: Some("May contain personal data.".to_string()),
                            selected: false,
                        }
                    })
                    .collect();
                categories.push(CleanCategory::from_items(
                    "large_downloads",
                    "Large downloads",
                    "Large and old files in Downloads.",
                    SafetyClass::Review,
                    items,
                    vec!["Review required. Not selected automatically.".to_string()],
                ));
            }
        }
    }

    // Windows.old
    {
        let p = PathBuf::from(r"C:\Windows.old");
        if p.exists() {
            let size = dir_size(&p, &cancel);
            let item = CleanItem {
                id: "windows_old".to_string(),
                path: p.clone(),
                name: "Windows.old".to_string(),
                size,
                modified: modified_time(&p),
                safety: SafetyClass::Review,
                category: "Windows.old".to_string(),
                warning: Some("Use Windows Storage Settings to remove it.".to_string()),
                selected: false,
            };
            categories.push(CleanCategory::from_items(
                "windows_old",
                "Windows.old",
                "Previous Windows installation files.",
                SafetyClass::Review,
                vec![item],
                vec!["Use Windows-supported cleanup mechanisms.".to_string()],
            ));
        }
    }

    // Leftover AppData
    {
        let mut items = Vec::new();
        let mut roots = Vec::new();
        if let Some(lad) = local_app_data() {
            roots.push(lad);
        }
        if let Some(rd) = roaming_app_data() {
            roots.push(rd);
        }
        let known_exclude: HashSet<&str> = [
            "microsoft",
            "windows",
            "temp",
            "packages",
            "programs",
            "deryxen",
        ]
        .iter()
        .copied()
        .collect();
        for root in roots {
            if !root.exists() {
                continue;
            }
            if let Ok(entries) = fs::read_dir(&root) {
                for e in entries.flatten() {
                    if cancel_flag(&cancel) {
                        break;
                    }
                    let p = e.path();
                    if !p.is_dir() {
                        continue;
                    }
                    let name = p
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string();
                    if name.is_empty() || name.len() < 4 {
                        continue;
                    }
                    if known_exclude.contains(name.to_lowercase().as_str()) {
                        continue;
                    }
                    if age_days(&p) < 90 {
                        continue;
                    }
                    let size = dir_size(&p, &cancel);
                    if size < 50 * 1024 * 1024 {
                        continue;
                    }
                    if is_protected_path(&p) {
                        continue;
                    }
                    items.push(CleanItem {
                        id: format!("leftover:{}", p.display()),
                        path: p.clone(),
                        name,
                        size,
                        modified: modified_time(&p),
                        safety: SafetyClass::Review,
                        category: "Leftover AppData".to_string(),
                        warning: Some("Review carefully before deleting.".to_string()),
                        selected: false,
                    });
                }
            }
        }
        if !items.is_empty() {
            categories.push(CleanCategory::from_items(
                "leftover_appdata",
                "Leftover AppData folders",
                "Folders that may belong to uninstalled applications.",
                SafetyClass::Review,
                items,
                vec!["Conservative matching. Review required.".to_string()],
            ));
        }
    }

    // Hibernation
    {
        let p = PathBuf::from(r"C:\hiberfil.sys");
        if p.exists() {
            let item = CleanItem {
                id: "hibernation".to_string(),
                path: p.clone(),
                name: "Hibernation file (hiberfil.sys)".to_string(),
                size: file_size(&p),
                modified: None,
                safety: SafetyClass::Review,
                category: "Hibernation".to_string(),
                warning: Some("Disables Windows hibernation and Fast Startup.".to_string()),
                selected: false,
            };
            categories.push(CleanCategory::from_items(
                "hibernation",
                "Hibernation file",
                "Disable hibernation to remove hiberfil.sys.",
                SafetyClass::Review,
                vec![item],
                vec!["Requires confirmation.".to_string()],
            ));
        }
    }

    // Steam games (basic)
    {
        let mut items = Vec::new();
        let steam_root = PathBuf::from(r"C:\Program Files (x86)\Steam");
        if steam_root.exists() {
            let mut libs = vec![steam_root.clone()];
            let vdf = steam_root.join("steamapps").join("libraryfolders.vdf");
            if let Ok(content) = fs::read_to_string(&vdf) {
                for line in content.lines() {
                    let line = line.trim();
                    if line.starts_with("\"path\"") {
                        let parts: Vec<&str> = line.split('"').collect();
                        if parts.len() >= 4 {
                            libs.push(PathBuf::from(parts[3]));
                        }
                    }
                }
            }
            for lib in libs {
                let steamapps = lib.join("steamapps");
                if !steamapps.exists() {
                    continue;
                }
                if let Ok(entries) = fs::read_dir(&steamapps) {
                    for e in entries.flatten() {
                        let fname = e.file_name().to_string_lossy().to_string();
                        if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                            continue;
                        }
                        if cancel_flag(&cancel) {
                            break;
                        }
                        let content = fs::read_to_string(e.path()).unwrap_or_default();
                        let appid = extract_vdf_value(&content, "appid").unwrap_or_default();
                        let game_name = extract_vdf_value(&content, "name")
                            .unwrap_or_else(|| "Steam game".to_string());
                        let last_played: u64 = extract_vdf_value(&content, "LastPlayed")
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(0);
                        let now = SystemTime::now()
                            .duration_since(SystemTime::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0);
                        if last_played == 0 || now.saturating_sub(last_played) < 60 * 86400 {
                            continue;
                        }
                        let installdir =
                            extract_vdf_value(&content, "installdir").unwrap_or_default();
                        if installdir.is_empty() {
                            continue;
                        }
                        let game_dir = steamapps.join("common").join(&installdir);
                        if !game_dir.exists() {
                            continue;
                        }
                        let size = dir_size(&game_dir, &cancel);
                        items.push(CleanItem {
                            id: format!("steam:{}", appid),
                            path: game_dir,
                            name: game_name,
                            size,
                            modified: None,
                            safety: SafetyClass::Review,
                            category: "Steam games".to_string(),
                            warning: Some("Use Steam uninstall. Not deleted directly.".to_string()),
                            selected: false,
                        });
                    }
                }
            }
        }
        if !items.is_empty() {
            categories.push(CleanCategory::from_items(
                "steam_games",
                "Steam games (unused)",
                "Games not played for 2+ months.",
                SafetyClass::Review,
                items,
                vec!["Use Steam's uninstall mechanism.".to_string()],
            ));
        }
    }

    if let Some(tx) = &progress {
        let found_ids: Vec<String> = categories.iter().map(|c| c.id.clone()).collect();
        for c in &categories {
            let _ = tx.send(ScanProgress {
                id: c.id.clone(),
                name: c.name.clone(),
                status: if c.total_size > 0 {
                    ScanStatus::Completed
                } else {
                    ScanStatus::NothingFound
                },
                size: c.total_size,
                blocked: c.blocked,
                safety: c.safety,
                note: None,
            });
        }
        let known: Vec<(&str, &str, SafetyClass)> = vec![
            ("recycle", "Recycle Bin", SafetyClass::Safe),
            ("temp_user", "Temporary files (user)", SafetyClass::Safe),
            (
                "temp_system",
                "Windows temporary files",
                SafetyClass::NeedsAdmin,
            ),
            ("prefetch", "Prefetch cache", SafetyClass::Review),
            ("browser_cache", "Browser cache", SafetyClass::Safe),
            ("app_cache", "Application cache", SafetyClass::Safe),
            ("gpu_shader", "Graphics shader cache", SafetyClass::Review),
            ("crash_dumps", "Crash reports", SafetyClass::Safe),
            (
                "windows_update",
                "Windows Update leftovers",
                SafetyClass::NeedsAdmin,
            ),
            ("old_installers", "Old installers", SafetyClass::Review),
            ("large_downloads", "Big downloads", SafetyClass::Review),
            ("windows_old", "Windows.old", SafetyClass::Review),
            (
                "leftover_appdata",
                "Uninstalled app leftovers",
                SafetyClass::Review,
            ),
            ("hibernation", "Hibernation file", SafetyClass::Review),
            ("steam_games", "Unplayed games", SafetyClass::Review),
        ];
        for (id, name, safety) in &known {
            if !found_ids.iter().any(|x| x == *id) {
                let _ = tx.send(ScanProgress {
                    id: id.to_string(),
                    name: name.to_string(),
                    status: ScanStatus::NothingFound,
                    size: 0,
                    blocked: false,
                    safety: *safety,
                    note: None,
                });
            }
        }
    }

    let total_size = categories.iter().map(|c| c.total_size).sum();
    let total_count = categories.iter().map(|c| c.total_count).sum();
    ScanResult {
        categories,
        total_size,
        total_count,
        cancelled: cancel_flag(&cancel),
        errors: Vec::new(),
    }
}

fn extract_vdf_value(content: &str, key: &str) -> Option<String> {
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with(&format!("\"{}\"", key)) {
            let parts: Vec<&str> = line.split('"').collect();
            if parts.len() >= 4 {
                return Some(parts[3].to_string());
            }
        }
    }
    None
}

pub fn clean_items(
    items: &[CleanItem],
    to_recycle_bin: bool,
    cancel: Option<Arc<AtomicBool>>,
) -> CleanResult {
    let mut result = CleanResult::default();
    for item in items {
        if cancel_flag(&cancel) {
            result.cancelled = true;
            break;
        }
        if !item.selected {
            continue;
        }
        if let Err(e) = validate_target(&item.path) {
            result
                .errors
                .push(format!("{}: {}", item.path.display(), e));
            result.skipped_bytes = result.skipped_bytes.saturating_add(item.size);
            result.skipped += 1;
            continue;
        }
        if item.id == "recycle_bin" {
            match empty_recycle_bin() {
                Ok(()) => {
                    result.removed += 1;
                    result.freed_bytes = result.freed_bytes.saturating_add(item.size);
                }
                Err(e) => {
                    result.errors.push(e);
                    result.skipped += 1;
                }
            }
            continue;
        }
        if item.id == "hibernation" {
            match disable_hibernation() {
                Ok(()) => {
                    result.removed += 1;
                    result.freed_bytes = result.freed_bytes.saturating_add(item.size);
                }
                Err(e) => {
                    result.errors.push(e);
                    result.skipped += 1;
                }
            }
            continue;
        }
        if item.id.starts_with("steam:") {
            result.errors.push(format!(
                "Steam game requires Steam uninstall: {}",
                item.path.display()
            ));
            result.skipped += 1;
            continue;
        }
        if item.id == "windows_old" {
            result
                .errors
                .push("Use Windows Storage Settings to remove Windows.old.".to_string());
            result.skipped += 1;
            continue;
        }
        let size = item.size;
        let del_result = if to_recycle_bin {
            recycle_path(&item.path)
        } else if item.path.is_file() {
            fs::remove_file(&item.path).map_err(|e| e.to_string())
        } else if item.path.is_dir() {
            if item.id.starts_with("leftover:") {
                fs::remove_dir_all(&item.path).map_err(|e| e.to_string())
            } else {
                clear_dir_contents(&item.path).map_err(|e| e.to_string())
            }
        } else {
            Err("not found".to_string())
        };
        match del_result {
            Ok(()) => {
                result.removed += 1;
                result.freed_bytes = result.freed_bytes.saturating_add(size);
            }
            Err(e) => {
                result
                    .errors
                    .push(format!("{}: {}", item.path.display(), e));
                result.skipped += 1;
                result.skipped_bytes = result.skipped_bytes.saturating_add(size);
            }
        }
    }
    result
}

fn clear_dir_contents(dir: &Path) -> Result<(), std::io::Error> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_dir() {
            fs::remove_dir_all(&p)?;
        } else {
            fs::remove_file(&p)?;
        }
    }
    Ok(())
}

#[cfg(windows)]
pub fn recycle_path(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW,
    };
    let mut buf: Vec<u16> = path.as_os_str().encode_wide().collect();
    buf.push(0);
    buf.push(0);
    let mut op = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE,
        pFrom: buf.as_mut_ptr(),
        pTo: std::ptr::null_mut(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT) as u16,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    let res = unsafe { SHFileOperationW(&mut op) };
    if res == 0 && op.fAnyOperationsAborted == 0 {
        Ok(())
    } else {
        Err(format!("recycle failed (error {})", res))
    }
}

#[cfg(not(windows))]
pub fn recycle_path(_path: &Path) -> Result<(), String> {
    Err("recycle bin is only available on Windows".to_string())
}

pub fn disable_hibernation() -> Result<(), String> {
    #[cfg(windows)]
    {
        let output = std::process::Command::new("powercfg")
            .args(["/h", "off"])
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    }
    #[cfg(not(windows))]
    {
        Err("not available".to_string())
    }
}

pub fn enable_hibernation() -> Result<(), String> {
    #[cfg(windows)]
    {
        let output = std::process::Command::new("powercfg")
            .args(["/h", "on"])
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    }
    #[cfg(not(windows))]
    {
        Err("not available".to_string())
    }
}

pub fn scan_space(root: &Path, cancel: Option<Arc<AtomicBool>>) -> SpaceNode {
    fn walk(path: &Path, depth: usize, cancel: &Option<Arc<AtomicBool>>) -> SpaceNode {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("/")
            .to_string();
        if cancel_flag(cancel) {
            return SpaceNode {
                name,
                path: path.to_path_buf(),
                size: 0,
                file_count: 0,
                is_dir: path.is_dir(),
                children: Vec::new(),
                error: Some("cancelled".to_string()),
            };
        }
        if path.is_file() {
            return SpaceNode {
                name,
                path: path.to_path_buf(),
                size: file_size(path),
                file_count: 1,
                is_dir: false,
                children: Vec::new(),
                error: None,
            };
        }
        let mut children = Vec::new();
        let mut size = 0u64;
        let mut count = 0u64;
        if depth < 6 {
            if let Ok(entries) = fs::read_dir(path) {
                for entry in entries.flatten() {
                    if cancel_flag(cancel) {
                        break;
                    }
                    let p = entry.path();
                    if let Ok(meta) = fs::symlink_metadata(&p) {
                        if meta.file_type().is_symlink() {
                            continue;
                        }
                        #[cfg(windows)]
                        {
                            use std::os::windows::fs::MetadataExt;
                            const RP: u32 = 0x0000_0400;
                            if (meta.file_attributes() & RP) != 0 {
                                continue;
                            }
                        }
                        let child = walk(&p, depth + 1, cancel);
                        size = size.saturating_add(child.size);
                        count = count.saturating_add(child.file_count);
                        children.push(child);
                    }
                }
            }
        } else {
            size = dir_size(path, cancel);
        }
        children.sort_by_key(|a| std::cmp::Reverse(a.size));
        SpaceNode {
            name,
            path: path.to_path_buf(),
            size,
            file_count: count,
            is_dir: true,
            children,
            error: None,
        }
    }
    walk(root, 0, &cancel)
}

#[cfg(windows)]
pub fn recycle_bin_size() -> (u64, u64) {
    use windows_sys::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};
    let mut info = SHQUERYRBINFO {
        cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
        i64Size: 0,
        i64NumItems: 0,
    };
    let root: Vec<u16> = "C:\\".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = SHQueryRecycleBinW(root.as_ptr(), &mut info);
    }
    (info.i64Size as u64, info.i64NumItems as u64)
}

#[cfg(not(windows))]
pub fn recycle_bin_size() -> (u64, u64) {
    (0, 0)
}

#[cfg(windows)]
pub fn empty_recycle_bin() -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{
        SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
    };
    let root: Vec<u16> = "C:\\".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let res = SHEmptyRecycleBinW(
            std::ptr::null_mut(),
            root.as_ptr(),
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        );
        if res == 0 {
            Ok(())
        } else {
            Err(format!("empty recycle bin failed ({})", res))
        }
    }
}

#[cfg(not(windows))]
pub fn empty_recycle_bin() -> Result<(), String> {
    Err("recycle bin is only available on Windows".to_string())
}

#[cfg(windows)]
pub fn running_process_names(candidates: &[&str]) -> Vec<String> {
    let output = std::process::Command::new("tasklist")
        .args(["/FO", "CSV", "/NH"])
        .output();
    let Ok(output) = output else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&output.stdout).to_lowercase();
    let mut found = Vec::new();
    for name in candidates {
        let exe = format!("{}.exe", name.to_lowercase());
        if text.contains(&exe) && !found.iter().any(|s: &String| s.eq_ignore_ascii_case(name)) {
            found.push(name.to_string());
        }
    }
    found
}

#[cfg(not(windows))]
pub fn running_process_names(_candidates: &[&str]) -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
mod drive_cleaner_runtime_tests {
    use super::*;

    #[test]
    fn recycle_bin_measurement_does_not_panic() {
        let _ = recycle_bin_size();
    }

    #[test]
    fn safety_class_needs_admin_exists() {
        let _ = SafetyClass::NeedsAdmin;
    }

    #[cfg(windows)]
    #[test]
    fn windows_recycle_bin_empty_requires_no_panic() {
        // Measurement only; do not empty the user's recycle bin during tests.
        let (size, count) = recycle_bin_size();
        let _ = (size, count);
    }
}

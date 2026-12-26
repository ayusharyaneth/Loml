//! Release metadata, version comparison and file verification for updates.
//!
//! Everything in this module is platform independent so it can be unit-tested
//! on any host. Network access lives in the desktop binary.

use serde_json::Value;
use std::cmp::Ordering;
use std::path::Path;

/// GitHub repository that hosts Deryxen releases, from the Cargo manifest.
pub const REPOSITORY_URL: &str = env!("CARGO_PKG_REPOSITORY");
/// Project releases page.
pub const RELEASES_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");
/// Issue tracker used for support questions and bug reports.
pub const SUPPORT_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues");
/// Licence text in the repository.
pub const LICENSE_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/LICENSE");
/// GitHub REST endpoint for the latest stable release.
pub const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/ayusharyaneth/Loml/releases/latest";

/// Wait this long after startup before an automatic check.
pub const AUTO_CHECK_DELAY_SECS: u64 = 10;
/// Minimum time between automatic checks after the last successful one.
pub const AUTO_CHECK_INTERVAL_SECS: i64 = 24 * 60 * 60;

/// A semantic version: major.minor.patch with an optional pre-release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    /// Pre-release identifiers, for example `beta.1`. Empty for a stable release.
    pub pre: Vec<String>,
}

impl Version {
    /// Parse `1.2.3`, `v1.2.3`, `1.2.3-beta.1` or `1.2.3+build`. Build metadata is ignored.
    pub fn parse(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        let trimmed = trimmed
            .strip_prefix('v')
            .or_else(|| trimmed.strip_prefix('V'))
            .unwrap_or(trimmed);
        let without_build = trimmed.split('+').next().unwrap_or(trimmed);
        let (core, pre) = match without_build.find('-') {
            Some(index) => (&without_build[..index], Some(&without_build[index + 1..])),
            None => (without_build, None),
        };
        let mut parts = core.split('.');
        let major = parse_number(parts.next()?)?;
        let minor = parse_number(parts.next()?)?;
        let patch = parse_number(parts.next()?)?;
        if parts.next().is_some() {
            return None;
        }
        let mut pre_ids = Vec::new();
        if let Some(pre) = pre {
            if pre.is_empty() {
                return None;
            }
            for id in pre.split('.') {
                if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                    return None;
                }
                pre_ids.push(id.to_string());
            }
        }
        Some(Self {
            major,
            minor,
            patch,
            pre: pre_ids,
        })
    }

    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }

    /// True when `self` is a strictly newer stable version than `current`.
    pub fn is_newer_than(&self, current: &Version) -> bool {
        self.cmp(current) == Ordering::Greater
    }
}

fn parse_number(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| compare_prerelease(&self.pre, &other.pre))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            write!(f, "-{}", self.pre.join("."))?;
        }
        Ok(())
    }
}

/// Semantic version pre-release rule: a pre-release is lower than the release,
/// numeric identifiers compare as numbers and are lower than text identifiers.
fn compare_prerelease(a: &[String], b: &[String]) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            for (left, right) in a.iter().zip(b.iter()) {
                let left_num = parse_number(left);
                let right_num = parse_number(right);
                let order = match (left_num, right_num) {
                    (Some(l), Some(r)) => l.cmp(&r),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => left.cmp(right),
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
            a.len().cmp(&b.len())
        }
    }
}

/// One downloadable file from a release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub download_url: String,
    pub size: u64,
    /// Lowercase SHA-256 hex digest reported by GitHub, when present.
    pub sha256: Option<String>,
}

/// The latest stable release, reduced to the fields Deryxen needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: Version,
    pub name: String,
    pub published_at: Option<String>,
    pub notes: String,
    pub page_url: String,
    pub installer: ReleaseAsset,
    pub checksums: Option<ReleaseAsset>,
}

/// Architecture label used in versioned installer asset names.
pub fn installer_arch_label(arch: &str) -> Option<&'static str> {
    match arch {
        "x64" => Some("x64"),
        "arm64" => Some("arm64"),
        _ => None,
    }
}

/// True when `name` is a versioned Deryxen installer for `arch`.
pub fn is_installer_asset(arch: &str, name: &str) -> bool {
    let Some(label) = installer_arch_label(arch) else {
        return false;
    };
    name.starts_with("Deryxen-v") && name.ends_with(&format!("-{label}.exe"))
}

/// Asset name of the checksum file for an architecture key.
pub fn checksum_asset_name(arch: &str) -> Option<String> {
    match arch {
        "x64" => Some("SHA256SUMS-x64.txt".to_string()),
        "arm64" => Some("SHA256SUMS-arm64.txt".to_string()),
        _ => None,
    }
}

fn parse_asset(value: &Value) -> Option<ReleaseAsset> {
    let name = value.get("name")?.as_str()?.trim().to_string();
    let download_url = value
        .get("browser_download_url")?
        .as_str()?
        .trim()
        .to_string();
    if name.is_empty() || !download_url.starts_with("https://") {
        return None;
    }
    let size = value.get("size").and_then(Value::as_u64).unwrap_or(0);
    let sha256 = value
        .get("digest")
        .and_then(Value::as_str)
        .and_then(parse_digest);
    Some(ReleaseAsset {
        name,
        download_url,
        size,
        sha256,
    })
}

/// Parse a GitHub asset digest such as `sha256:abc...`.
fn parse_digest(text: &str) -> Option<String> {
    let hex = text.trim().strip_prefix("sha256:")?;
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hex.to_ascii_lowercase())
    } else {
        None
    }
}

/// Parse the GitHub "latest release" JSON for the given architecture.
/// Rejects drafts, pre-releases, missing assets and insecure URLs.
pub fn parse_release(json: &str, arch: &str) -> Result<ReleaseInfo, String> {
    let root: Value = serde_json::from_str(json)
        .map_err(|_| "The release information was not valid.".to_string())?;
    if !root.is_object() {
        return Err("The release information was not valid.".to_string());
    }
    if let Some(message) = root.get("message").and_then(Value::as_str) {
        if root.get("tag_name").is_none() {
            return Err(format!("GitHub answered: {message}"));
        }
    }
    if root.get("draft").and_then(Value::as_bool).unwrap_or(false) {
        return Err("The latest release is still a draft.".to_string());
    }
    if root
        .get("prerelease")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Err("The latest release is a pre-release, not a stable version.".to_string());
    }
    let tag = root
        .get("tag_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "The release has no version tag.".to_string())?
        .to_string();
    let version = Version::parse(&tag)
        .ok_or_else(|| format!("The release version \"{tag}\" could not be read."))?;
    let arch_label = match arch {
        "x64" => "x64",
        "arm64" => "arm64",
        _ => return Err(format!("Deryxen has no installer for \"{arch}\".")),
    };
    // Release asset names are versioned, e.g. Deryxen-v2.0.0-x64.exe.
    let installer_name = format!("Deryxen-{tag}-{arch_label}.exe");
    let checksum_name = checksum_asset_name(arch);
    let assets = root
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| "The release has no downloadable files.".to_string())?;
    let mut installer = None;
    let mut checksums = None;
    for asset in assets {
        let Some(parsed) = parse_asset(asset) else {
            continue;
        };
        if parsed.name == installer_name {
            installer = Some(parsed);
        } else if Some(&parsed.name) == checksum_name.as_ref() {
            checksums = Some(parsed);
        }
    }
    let installer = installer
        .ok_or_else(|| format!("The release does not include {installer_name} for this PC."))?;
    let page_url = root
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|s| s.starts_with("https://"))
        .unwrap_or(RELEASES_URL)
        .to_string();
    let name = root
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&tag)
        .to_string();
    let published_at = root
        .get("published_at")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let notes = root
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Ok(ReleaseInfo {
        tag,
        version,
        name,
        published_at,
        notes,
        page_url,
        installer,
        checksums,
    })
}

/// True when the release is a newer stable version than `current`.
pub fn is_update_available(current: &str, release: &ReleaseInfo) -> bool {
    if release.version.is_prerelease() {
        return false;
    }
    match Version::parse(current) {
        Some(current) => release.version.is_newer_than(&current),
        None => false,
    }
}

/// Find the SHA-256 hash of `filename` in a `sha256sum` style file.
pub fn parse_checksums(text: &str, filename: &str) -> Option<String> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(name) = parts.next() else {
            continue;
        };
        let name = name.trim_start_matches('*');
        if name.eq_ignore_ascii_case(filename)
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Decide which hash to trust for the installer. When both the release digest
/// and the checksum file give a hash, they must agree.
pub fn expected_sha256(
    digest_sha256: Option<&str>,
    checksum_file: Option<&str>,
    checksum_text: Option<&str>,
) -> Result<String, String> {
    let from_file = checksum_text
        .zip(checksum_file)
        .and_then(|(text, name)| parse_checksums(text, name));
    match (digest_sha256, from_file) {
        (Some(a), Some(b)) if a.eq_ignore_ascii_case(&b) => Ok(b),
        (Some(_), Some(_)) => Err(
            "The release checksum does not match GitHub's file digest. The update was not verified."
                .to_string(),
        ),
        (Some(a), None) => Ok(a.to_ascii_lowercase()),
        (None, Some(b)) => Ok(b),
        (None, None) => Err(
            "No SHA-256 checksum is published for this update. Deryxen will not run an unverified file."
                .to_string(),
        ),
    }
}

/// True when an automatic check should run now.
pub fn auto_check_due(
    enabled: bool,
    last_checked: Option<i64>,
    now: i64,
    startup_elapsed_secs: u64,
) -> bool {
    if !enabled || startup_elapsed_secs < AUTO_CHECK_DELAY_SECS {
        return false;
    }
    !matches!(last_checked, Some(ts) if ts > 0 && now >= ts && now - ts < AUTO_CHECK_INTERVAL_SECS)
}

/// Short release date such as `20 Dec 2026` from an RFC 3339 timestamp.
pub fn format_release_date(rfc3339: &str) -> Option<String> {
    let parsed = chrono::DateTime::parse_from_rfc3339(rfc3339).ok()?;
    Some(parsed.format("%d %b %Y").to_string())
}

/// Local date and time for a Unix timestamp, such as `20 Dec 2026, 15:20`.
pub fn format_local_time(unix_seconds: i64) -> Option<String> {
    let utc = chrono::DateTime::from_timestamp(unix_seconds, 0)?;
    Some(
        utc.with_timezone(&chrono::Local)
            .format("%d %b %Y, %H:%M")
            .to_string(),
    )
}

/// Make release notes short and readable for the About card.
pub fn brief_notes(body: &str, max_lines: usize, max_chars: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    for raw in body.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        // Skip Markdown table separator rows such as `| --- | --- |`.
        if line.starts_with('|') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')) {
            continue;
        }
        let cleaned = line.trim_start_matches('#').trim();
        if cleaned.is_empty() {
            continue;
        }
        lines.push(cleaned.to_string());
        if lines.len() >= max_lines {
            break;
        }
    }
    let mut out = String::new();
    for line in lines {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&line);
    }
    let count = out.chars().count();
    if count > max_chars {
        out = out.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
    }
    out
}

// ---------------------------------------------------------------------------
// SHA-256 (FIPS 180-4), used to verify downloaded updates.
// ---------------------------------------------------------------------------

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Streaming SHA-256 hasher.
pub struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffer_len: usize,
    total_len: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buffer: [0u8; 64],
            buffer_len: 0,
            total_len: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buffer_len > 0 {
            let take = (64 - self.buffer_len).min(data.len());
            self.buffer[self.buffer_len..self.buffer_len + take].copy_from_slice(&data[..take]);
            self.buffer_len += take;
            data = &data[take..];
            if self.buffer_len == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffer_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffer_len = data.len();
        }
    }

    pub fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        // Append 0x80 and zeros until the length is at offset 56 of the block.
        let mut pad = vec![0x80u8];
        while (self.total_len + pad.len() as u64) % 64 != 56 {
            pad.push(0);
        }
        self.update(&pad);
        // Appending the 8 length bytes completes the final block and compresses it.
        self.update(&bit_len.to_be_bytes());
        self.buffer_len = 0;
        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    pub fn hex(self) -> String {
        let digest = self.finalize();
        let mut out = String::with_capacity(64);
        for byte in digest {
            out.push_str(&format!("{byte:02x}"));
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

/// SHA-256 hex digest of a byte slice.
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.hex()
}

/// SHA-256 hex digest of a file, read in small chunks.
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.hex())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_release(tag: &str, arch: &str, digest: &str) -> String {
        let arch_label = if arch == "arm64" { "arm64" } else { "x64" };
        let arch_installer = format!("Deryxen-{tag}-{arch_label}.exe");
        format!(
            r##"{{
              "tag_name": "{tag}",
              "name": "Deryxen {tag}",
              "draft": false,
              "prerelease": false,
              "published_at": "2026-12-20T15:06:46Z",
              "html_url": "https://github.com/ayusharyaneth/Loml/releases/tag/{tag}",
              "body": "Deryxen {tag} release.\n\nFixes and improvements.",
              "assets": [
                {{
                  "name": "{arch_installer}",
                  "size": 4700000,
                  "digest": "sha256:{digest}",
                  "browser_download_url": "https://github.com/ayusharyaneth/Loml/releases/download/{tag}/{arch_installer}"
                }},
                {{
                  "name": "SHA256SUMS-x64.txt",
                  "size": 188,
                  "browser_download_url": "https://github.com/ayusharyaneth/Loml/releases/download/{tag}/SHA256SUMS-x64.txt"
                }},
                {{
                  "name": "SHA256SUMS-arm64.txt",
                  "size": 192,
                  "browser_download_url": "https://github.com/ayusharyaneth/Loml/releases/download/{tag}/SHA256SUMS-arm64.txt"
                }}
              ]
            }}"##
        )
    }

    #[test]
    fn semver_comparison_is_numeric_and_handles_prerelease() {
        let v = |s: &str| Version::parse(s).unwrap();
        assert_eq!(v("1.2.3"), v("v1.2.3"));
        assert_eq!(v("1.2.3+build.5"), v("1.2.3"));
        assert!(v("1.10.0").is_newer_than(&v("1.9.9")));
        assert!(v("2.0.0").is_newer_than(&v("1.99.99")));
        assert!(v("1.2.4").is_newer_than(&v("1.2.3")));
        assert!(!v("1.2.3").is_newer_than(&v("1.2.3")));
        assert!(v("1.2.3").is_newer_than(&v("1.2.3-rc.1")));
        assert!(v("1.2.3-beta.2").is_newer_than(&v("1.2.3-beta.1")));
        assert!(v("1.2.3-beta.10").is_newer_than(&v("1.2.3-beta.2")));
        assert!(v("1.2.3-beta.1").is_newer_than(&v("1.2.3-alpha.9")));
        assert!(!v("1.2.3-beta.1").is_newer_than(&v("1.2.3")));
        assert!(v("1.2.3-rc.1").is_prerelease());
        assert!(!v("1.2.3").is_prerelease());
    }

    #[test]
    fn invalid_versions_are_rejected() {
        for bad in ["", "1", "1.2", "1.2.3.4", "1.2.x", "v", "1.2.3-", "1.2.3+"] {
            if bad == "1.2.3+" {
                // Build metadata with an empty value is ignored by the parser.
                assert!(Version::parse(bad).is_some());
            } else {
                assert!(Version::parse(bad).is_none(), "should reject {bad:?}");
            }
        }
    }

    #[test]
    fn release_parsing_selects_the_right_architecture() {
        let digest = "a".repeat(64);
        let json = sample_release("v1.2.0", "x64", &digest);
        let x64 = parse_release(&json, "x64").unwrap();
        assert_eq!(x64.version, Version::parse("1.2.0").unwrap());
        assert_eq!(x64.installer.name, "Deryxen-v1.2.0-x64.exe");
        assert_eq!(x64.installer.size, 4_700_000);
        assert_eq!(x64.installer.sha256.as_deref(), Some(digest.as_str()));
        assert_eq!(x64.checksums.as_ref().unwrap().name, "SHA256SUMS-x64.txt");
        assert_eq!(x64.published_at.as_deref(), Some("2026-12-20T15:06:46Z"));
        assert!(x64.notes.contains("Fixes and improvements."));

        // The x64-only release has no arm64 installer.
        assert!(parse_release(&json, "arm64").is_err());

        let arm_json = sample_release("v1.2.0", "arm64", "");
        let arm = parse_release(&arm_json, "arm64").unwrap();
        assert_eq!(arm.installer.name, "Deryxen-v1.2.0-arm64.exe");
        assert_eq!(arm.installer.sha256, None);
        assert_eq!(arm.checksums.as_ref().unwrap().name, "SHA256SUMS-arm64.txt");
    }

    #[test]
    fn release_parsing_rejects_bad_metadata() {
        assert!(parse_release("not json", "x64").is_err());
        assert!(parse_release(r#"{"message":"API rate limit exceeded"}"#, "x64").is_err());
        let pre = sample_release("v1.2.0", "x64", "")
            .replace("\"prerelease\": false", "\"prerelease\": true");
        assert!(parse_release(&pre, "x64").is_err());
        let draft =
            sample_release("v1.2.0", "x64", "").replace("\"draft\": false", "\"draft\": true");
        assert!(parse_release(&draft, "x64").is_err());
        let bad_tag = sample_release("nightly", "x64", "");
        assert!(parse_release(&bad_tag, "x64").is_err());
        let insecure = sample_release("v1.2.0", "x64", "")
            .replace("https://github.com/ayusharyaneth", "http://example.com");
        assert!(parse_release(&insecure, "x64").is_err());
    }

    #[test]
    fn update_availability_uses_semver() {
        let json = sample_release("v1.10.0", "x64", "");
        let release = parse_release(&json, "x64").unwrap();
        assert!(is_update_available("1.9.9", &release));
        assert!(is_update_available("1.1.0", &release));
        assert!(!is_update_available("1.10.0", &release));
        assert!(!is_update_available("1.11.0", &release));
        assert!(!is_update_available("not-a-version", &release));

        let same = parse_release(&sample_release("v1.1.0", "x64", ""), "x64").unwrap();
        assert!(!is_update_available("1.1.0", &same));
    }

    #[test]
    fn checksum_parsing_and_expected_hash_rules() {
        let hash = "066070f192c71a373536b64e85a3c2370c041e395f71b0089a969aa415264e7e";
        let text = format!("{hash}  Deryxen-v1.2.0-x64.exe\nbbb  Deryxen-Windows-x64.exe\n");
        assert_eq!(
            parse_checksums(&text, "Deryxen-v1.2.0-x64.exe").as_deref(),
            Some(hash)
        );
        assert_eq!(parse_checksums(&text, "missing.exe"), None);
        assert_eq!(
            expected_sha256(Some(hash), Some("Deryxen-v1.2.0-x64.exe"), Some(&text)),
            Ok(hash.to_string())
        );
        assert_eq!(
            expected_sha256(None, Some("Deryxen-v1.2.0-x64.exe"), Some(&text)),
            Ok(hash.to_string())
        );
        assert_eq!(
            expected_sha256(Some(hash), None, None),
            Ok(hash.to_string())
        );
        assert!(expected_sha256(None, None, None).is_err());
        assert!(expected_sha256(
            Some(&"c".repeat(64)),
            Some("Deryxen-v1.2.0-x64.exe"),
            Some(&text)
        )
        .is_err());
    }

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // Streaming in small pieces gives the same digest.
        let data = vec![b'x'; 1000];
        let mut hasher = Sha256::new();
        for chunk in data.chunks(7) {
            hasher.update(chunk);
        }
        assert_eq!(hasher.hex(), sha256_hex(&data));
    }

    #[test]
    fn sha256_file_hashes_on_disk_content() {
        let dir = std::env::temp_dir().join(format!("deryxen-sha-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("payload.bin");
        std::fs::write(&file, b"abc").unwrap();
        assert_eq!(
            sha256_file(&file).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn auto_check_delay_interval_and_disable() {
        let now = 1_000_000;
        let day = AUTO_CHECK_INTERVAL_SECS;
        assert!(!auto_check_due(false, None, now, 60));
        assert!(!auto_check_due(true, None, now, 3));
        assert!(auto_check_due(true, None, now, AUTO_CHECK_DELAY_SECS));
        // A recent successful check blocks a new automatic check.
        assert!(!auto_check_due(true, Some(now - 600), now, 120));
        // A check older than the interval is due.
        assert!(auto_check_due(true, Some(now - day - 1), now, 120));
        assert!(auto_check_due(true, Some(now - day), now, 120));
        // A clock that moved backwards still allows a check.
        assert!(auto_check_due(true, Some(now + 500), now, 120));
    }

    #[test]
    fn release_dates_and_notes_are_formatted() {
        assert_eq!(
            format_release_date("2026-12-20T15:06:46Z").as_deref(),
            Some("20 Dec 2026")
        );
        assert_eq!(format_release_date("no date"), None);
        assert!(format_local_time(1_800_000_000).is_some());
        assert!(format_local_time(i64::MAX).is_none());
        let notes = brief_notes(
            "## Deryxen v1.2.0\n\n| Asset | Notes |\n| --- | --- |\n| a | b |\n\nFirst line.\nSecond line.",
            8,
            200,
        );
        assert!(notes.starts_with("Deryxen v1.2.0"));
        assert!(notes.contains("First line."));
        assert!(!notes.contains("| --- |"));
        let long = "word ".repeat(100);
        let short = brief_notes(&long, 8, 40);
        assert_eq!(short.chars().count(), 40);
        assert!(short.ends_with('…'));
    }
}

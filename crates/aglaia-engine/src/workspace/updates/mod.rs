//! Safe per-user update check, verified staging, and installer handoff via
//! GitHub Releases. Downloads are written into `%LOCALAPPDATA%\InsomniaPainter\updates`
//! and verified against `SHA256SUMS.txt` before touching any installed binary.

use std::{
    fs::{self, File},
    io::{BufReader, Read, Write},
    path::{Path, PathBuf},
};

use super::directory;

mod http;
mod json;
mod sha256;

pub const REPO: &str = "SanzharKuandyk/aglaia";
const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/SanzharKuandyk/aglaia/releases/latest";
const INSTALLER_SUFFIX: &str = "-windows-x64-setup.exe";
const CHECKSUMS_ASSET: &str = "SHA256SUMS.txt";
const MAX_MANIFEST_BYTES: u64 = 512 * 1024;
const MAX_INSTALLER_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    /// Parse a stable `MAJOR.MINOR.PATCH` release tag (with optional leading `v`).
    /// Prerelease suffixes such as `-rc.1` are rejected so unstable tags never auto-offer.
    pub fn parse(tag: &str) -> Option<Self> {
        let trimmed = tag.trim().strip_prefix('v').unwrap_or(tag.trim());
        let mut parts = trimmed.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: Version,
    pub tag: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
    pub checksums_url: String,
    pub release_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateCheck {
    UpToDate { current: String },
    Available(ReleaseInfo),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagedUpdate {
    pub version: String,
    pub installer: PathBuf,
    pub sha256: String,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn updates_dir() -> Result<PathBuf, String> {
    let dir = directory()
        .map_err(|_| "Application data directory unavailable".to_owned())?
        .join("updates");
    Ok(dir)
}

/// Remove previously staged installers after a completed or abandoned update.
pub fn cleanup_staged() {
    let Ok(dir) = updates_dir() else {
        return;
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            let _ = fs::remove_file(path);
        }
    }
}

fn is_trusted_github_url(url: &str) -> bool {
    let Ok((host, _)) = http::split_https_url(url) else {
        return false;
    };
    host == "github.com" || host == "api.github.com" || host.ends_with(".githubusercontent.com")
}

fn safe_asset_filename(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains(':')
        && !name.contains("..")
        && !name.chars().any(char::is_control)
        && name.ends_with(INSTALLER_SUFFIX)
}

fn select_release(payload: &str, current: Version) -> Result<UpdateCheck, String> {
    let parsed = json::parse_release(payload)?;
    if parsed.draft || parsed.prerelease {
        return Ok(UpdateCheck::UpToDate {
            current: current.to_string(),
        });
    }
    let Some(version) = Version::parse(&parsed.tag_name) else {
        return Ok(UpdateCheck::UpToDate {
            current: current.to_string(),
        });
    };
    if version <= current {
        return Ok(UpdateCheck::UpToDate {
            current: current.to_string(),
        });
    }

    let expected_name = format!("Aglaia-{version}{INSTALLER_SUFFIX}");
    let installer = parsed
        .assets
        .iter()
        .find(|a| a.name == expected_name)
        .or_else(|| parsed.assets.iter().find(|a| safe_asset_filename(&a.name)))
        .ok_or_else(|| format!("Release v{version} has no Windows installer asset yet"))?;
    let checksums = parsed
        .assets
        .iter()
        .find(|a| a.name == CHECKSUMS_ASSET)
        .ok_or_else(|| {
            format!("Release v{version} is missing {CHECKSUMS_ASSET} verification manifest")
        })?;

    if !safe_asset_filename(&installer.name) {
        return Err("Release installer filename failed validation".into());
    }
    if !is_trusted_github_url(&installer.download_url)
        || !is_trusted_github_url(&checksums.download_url)
    {
        return Err("Release download URL is not a trusted GitHub HTTPS endpoint".into());
    }
    if installer.size > MAX_INSTALLER_BYTES {
        return Err("Release installer exceeds safety size limit".into());
    }

    Ok(UpdateCheck::Available(ReleaseInfo {
        version,
        tag: parsed.tag_name,
        asset_name: installer.name.clone(),
        asset_url: installer.download_url.clone(),
        asset_size: installer.size,
        checksums_url: checksums.download_url.clone(),
        release_url: parsed.html_url,
    }))
}

fn parse_checksum(manifest: &str, asset_name: &str) -> Result<String, String> {
    let manifest = manifest.strip_prefix('\u{FEFF}').unwrap_or(manifest);
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(name) = parts.next() else {
            continue;
        };
        let clean_name = name.trim_start_matches('*');
        if clean_name == asset_name {
            if hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Ok(hash.to_ascii_lowercase());
            }
            return Err("Malformed SHA-256 entry in SHA256SUMS.txt".into());
        }
    }
    Err(format!("No SHA-256 entry found for {asset_name}"))
}

fn get_text(url: &str, accept: Option<&str>) -> Result<String, String> {
    let mut bytes = Vec::new();
    let status = http::get_stream(url, accept, MAX_MANIFEST_BYTES, &mut |chunk| {
        bytes.extend_from_slice(chunk);
        Ok(())
    })?;
    match status {
        200 => String::from_utf8(bytes).map_err(|_| "Release response was not valid UTF-8".into()),
        404 => Err("No published GitHub Releases found yet".into()),
        403 => Err("GitHub API rate limit reached; try again later".into()),
        code => Err(format!("GitHub Releases returned HTTP {code}")),
    }
}

pub fn check_latest() -> Result<UpdateCheck, String> {
    let current = Version::parse(current_version())
        .ok_or_else(|| "Invalid embedded application version".to_owned())?;
    let payload = get_text(LATEST_RELEASE_URL, Some("application/vnd.github+json"))?;
    select_release(&payload, current)
}

pub fn download_and_verify(release: &ReleaseInfo) -> Result<StagedUpdate, String> {
    if !safe_asset_filename(&release.asset_name)
        || !is_trusted_github_url(&release.asset_url)
        || !is_trusted_github_url(&release.checksums_url)
    {
        return Err("Refusing to download unverified release source".into());
    }

    let manifest = get_text(&release.checksums_url, None)?;
    let expected_sha = parse_checksum(&manifest, &release.asset_name)?;

    let dir = updates_dir()?;
    fs::create_dir_all(&dir).map_err(|e| format!("Could not prepare updates folder: {e}"))?;
    let final_path = dir.join(&release.asset_name);
    let part_path = dir.join(format!(
        "{}.{}.part",
        release.asset_name,
        uuid::Uuid::new_v4()
    ));

    let download_result = (|| -> Result<String, String> {
        let mut file = File::create(&part_path)
            .map_err(|e| format!("Could not create temp installer: {e}"))?;
        let mut hasher = sha256::Hasher::new();
        let mut written: u64 = 0;

        let status = http::get_stream(
            &release.asset_url,
            None,
            MAX_INSTALLER_BYTES,
            &mut |chunk| {
                file.write_all(chunk)
                    .map_err(|e| format!("Could not write installer to disk: {e}"))?;
                hasher.update(chunk);
                written = written.saturating_add(chunk.len() as u64);
                Ok(())
            },
        )?;
        if status != 200 {
            return Err(format!("Installer download returned HTTP {status}"));
        }
        file.flush()
            .map_err(|e| format!("Could not flush installer to disk: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("Could not sync installer to disk: {e}"))?;
        if release.asset_size > 0 && written != release.asset_size {
            return Err(format!(
                "Installer size mismatch (got {written} bytes, expected {})",
                release.asset_size
            ));
        }
        Ok(hasher.finish_hex())
    })();

    let actual_sha = match download_result {
        Ok(hash) => hash,
        Err(err) => {
            let _ = fs::remove_file(&part_path);
            return Err(err);
        }
    };

    if actual_sha != expected_sha {
        let _ = fs::remove_file(&part_path);
        return Err("Installer SHA-256 verification failed; download discarded".into());
    }

    let _ = fs::remove_file(&final_path);
    fs::rename(&part_path, &final_path).map_err(|e| {
        let _ = fs::remove_file(&part_path);
        format!("Could not finalize staged installer: {e}")
    })?;

    Ok(StagedUpdate {
        version: release.version.to_string(),
        installer: final_path,
        sha256: actual_sha,
    })
}

fn hash_file(path: &Path) -> Result<String, String> {
    let file =
        File::open(path).map_err(|_| "Staged installer is no longer available".to_owned())?;
    let mut reader = BufReader::new(file);
    let mut hasher = sha256::Hasher::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Could not verify staged installer: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finish_hex())
}

/// Re-verify the staged installer on disk and hand off to Inno Setup so it can
/// silently replace `%LOCALAPPDATA%\Programs\Aglaia` once this process exits.
#[cfg(windows)]
pub fn launch_installer(staged: &StagedUpdate) -> Result<(), String> {
    let verified = hash_file(&staged.installer)?;
    if verified != staged.sha256 {
        let _ = fs::remove_file(&staged.installer);
        return Err("Staged installer changed on disk; aborted for safety".into());
    }
    std::process::Command::new(&staged.installer)
        .args([
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/CLOSEAPPLICATIONS",
            "/LAUNCHAFTERUPDATE",
        ])
        .spawn()
        .map_err(|e| format!("Could not start installer: {e}"))?;
    Ok(())
}

#[cfg(not(windows))]
pub fn launch_installer(_staged: &StagedUpdate) -> Result<(), String> {
    let _ = hash_file;
    Err("Automatic Windows installer handoff is only supported on Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_orders_stable_semver_tags_only() {
        let v020 = Version::parse("v0.2.0").unwrap();
        let v021 = Version::parse("0.2.1").unwrap();
        let v0100 = Version::parse("v0.10.0").unwrap();
        assert!(v020 < v021);
        assert!(v021 < v0100);
        assert!(Version::parse("v0.3.0-beta.1").is_none());
        assert!(Version::parse("v0.2").is_none());
    }

    #[test]
    fn selects_valid_release_and_rejects_untrusted_or_incomplete_ones() {
        let payload = r#"{
            "tag_name": "v0.3.0",
            "html_url": "https://github.com/SanzharKuandyk/aglaia/releases/tag/v0.3.0",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "Aglaia-0.3.0-windows-x64-setup.exe",
                    "size": 1024,
                    "browser_download_url": "https://github.com/SanzharKuandyk/aglaia/releases/download/v0.3.0/Aglaia-0.3.0-windows-x64-setup.exe"
                },
                {
                    "name": "SHA256SUMS.txt",
                    "size": 128,
                    "browser_download_url": "https://github.com/SanzharKuandyk/aglaia/releases/download/v0.3.0/SHA256SUMS.txt"
                }
            ]
        }"#;
        let current = Version::parse("0.2.0").unwrap();
        let UpdateCheck::Available(info) = select_release(payload, current).unwrap() else {
            panic!("expected available update");
        };
        assert_eq!(info.version, Version::parse("0.3.0").unwrap());
        assert_eq!(info.asset_name, "Aglaia-0.3.0-windows-x64-setup.exe");

        // Already on 0.3.0 -> up to date.
        assert!(matches!(
            select_release(payload, Version::parse("0.3.0").unwrap()).unwrap(),
            UpdateCheck::UpToDate { .. }
        ));

        // Missing SHA256SUMS.txt -> error.
        let missing_sums = r#"{
            "tag_name": "v0.3.0",
            "html_url": "https://github.com/SanzharKuandyk/aglaia/releases/tag/v0.3.0",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "Aglaia-0.3.0-windows-x64-setup.exe",
                    "size": 1024,
                    "browser_download_url": "https://github.com/SanzharKuandyk/aglaia/releases/download/v0.3.0/Aglaia-0.3.0-windows-x64-setup.exe"
                }
            ]
        }"#;
        assert!(select_release(missing_sums, current).is_err());

        // Untrusted host -> rejected.
        let evil_host = payload.replace(
            "https://github.com/SanzharKuandyk",
            "https://evil.example/SanzharKuandyk",
        );
        assert!(select_release(&evil_host, current).is_err());
    }

    #[test]
    fn parses_sha256sums_manifest_strictly() {
        let sum = "a".repeat(64);
        let manifest = format!(
            "{}  Aglaia-0.3.0-windows-x64-portable.zip\n{}  Aglaia-0.3.0-windows-x64-setup.exe\n",
            "0".repeat(64),
            sum
        );
        assert_eq!(
            parse_checksum(&manifest, "Aglaia-0.3.0-windows-x64-setup.exe").unwrap(),
            sum
        );
        assert!(parse_checksum(&manifest, "missing.exe").is_err());
        assert!(
            parse_checksum(
                "not-a-hash  Aglaia-0.3.0-windows-x64-setup.exe",
                "Aglaia-0.3.0-windows-x64-setup.exe"
            )
            .is_err()
        );
        // UTF-8 BOM on line 1 is stripped cleanly, and colons in asset names are rejected.
        let bom_manifest = format!("\u{FEFF}{sum}  Aglaia-0.3.0-windows-x64-setup.exe\n");
        assert_eq!(
            parse_checksum(&bom_manifest, "Aglaia-0.3.0-windows-x64-setup.exe").unwrap(),
            sum
        );
        assert!(!safe_asset_filename("D:Aglaia-0.3.0-windows-x64-setup.exe"));
        assert!(!safe_asset_filename("foo:bar-windows-x64-setup.exe"));
    }
}

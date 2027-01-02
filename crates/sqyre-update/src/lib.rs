//! Check GitHub Releases for a newer Sqyre build and self-replace the running binary,
//! and fetch the files Sqyre does not carry itself ([`Pinned`], [`parts`]).
//!
//! Supported install shapes: Linux raw binary, Linux AppImage (`$APPIMAGE`), Windows `.exe`.
//! Flatpak installs (`FLATPAK_ID`) are unsupported — use `flatpak update` instead.
//! On Windows the install is always written as `sqyre.exe` (even if the running file was a
//! versioned release name). Other platforms compile but return [`UpdateError::Unsupported`].
//!
//! Updates require a `SHA256SUMS` asset plus `SHA256SUMS.sig` (Ed25519 over a
//! version-bound manifest — see [`sign::manifest_message`]). The selected zip is
//! size-capped and hash-verified before staging.

mod env;
pub mod parts;
mod pinned;
pub mod sign;
mod version;

pub use pinned::{Pinned, PinnedError};
pub use sign::{embedded_verifying_key, SignError};
pub use version::{parse_release_version, strip_v, VersionParts};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use thiserror::Error;
use version::{is_dev_build, version_newer};

const USER_AGENT: &str = "Sqyre-Updater";
/// The binary's name, which staged update payloads carry.
const BINARY_NAME: &str = "sqyre";
const API_LATEST: &str = "https://api.github.com/repos/luhrMan/Sqyre/releases/latest";
const API_RELEASES: &str = "https://api.github.com/repos/luhrMan/Sqyre/releases?per_page=10";
const CHECKSUMS_NAME: &str = "SHA256SUMS";
const CHECKSUMS_SIG_NAME: &str = "SHA256SUMS.sig";
const CHANGELOG_NAME: &str = "CHANGELOG.md";
/// Canonical Windows install name (release zips ship a versioned `.exe`).
const WINDOWS_EXE_NAME: &str = "sqyre.exe";
/// Hard cap on release zip downloads (bytes).
const MAX_ASSET_BYTES: u64 = 200 * 1024 * 1024;
/// Cap for the checksums text file.
const MAX_CHECKSUMS_BYTES: u64 = 64 * 1024;
/// Cap for the checksums signature file.
const MAX_CHECKSUMS_SIG_BYTES: u64 = 4 * 1024;
/// Cap for the changelog.
const MAX_CHANGELOG_BYTES: u64 = 1024 * 1024;
/// Cap for GitHub API JSON bodies.
const MAX_API_BYTES: u64 = 2 * 1024 * 1024;
/// A dead network ends a request instead of holding it open.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
/// The whole of the largest download, on a slow line.
const BODY_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Redirect hops allowed while downloading; every hop is re-checked against the
/// host allowlist.
const MAX_REDIRECTS: u32 = 5;

/// Result of comparing the running build against the latest GitHub release.
#[derive(Debug, Clone)]
pub enum UpdateStatus {
    UpToDate,
    Available {
        version: String,
        asset: ReleaseAsset,
        /// The release's `CHANGELOG.md`, every version's notes.
        changelog: String,
    },
}

/// A downloadable release asset selected for this install shape.
#[derive(Debug, Clone)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Lowercase hex SHA-256 of the zip (from release `SHA256SUMS`).
    pub sha256: String,
}

/// Extracted update file ready to replace the running install.
///
/// Holds the staging directory open: dropping this removes the staged payload.
/// The directory is created by `tempfile` (mode 0700 on Unix) rather than at a
/// predictable path, and [`apply`] re-hashes the payload immediately before
/// installing it, so a swap between staging and apply cannot land.
#[derive(Debug)]
pub struct StagedUpdate {
    /// Path to the extracted binary / AppImage on disk (temp).
    pub staged_path: PathBuf,
    /// Absolute path that will be replaced.
    pub target_path: PathBuf,
    /// SHA-256 of the extracted payload, re-checked by [`apply`].
    staged_sha256: String,
    /// Owns the staging directory for the lifetime of this value.
    _staging: tempfile::TempDir,
}

#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("auto-update is not supported on this platform")]
    Unsupported,
    #[error(
        "Flatpak installs update via flatpak update / your software center (not in-app self-replace)"
    )]
    Flatpak,
    #[error("dev builds (version {0}) do not auto-update")]
    DevBuild(String),
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("failed to parse GitHub release JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("no matching release asset for this install")]
    NoMatchingAsset,
    #[error("no published release found")]
    NoRelease,
    #[error("release is missing SHA256SUMS checksums")]
    MissingChecksums,
    #[error("release is missing SHA256SUMS.sig")]
    MissingChecksumSignature,
    #[error(transparent)]
    Signature(#[from] SignError),
    #[error("release is missing CHANGELOG.md")]
    MissingChangelog,
    #[error("no SHA-256 entry for asset {0}")]
    MissingAssetChecksum(String),
    #[error("download URL is not an allowed GitHub host: {0}")]
    BadDownloadUrl(String),
    #[error("asset too large ({0} bytes; max {MAX_ASSET_BYTES})")]
    AssetTooLarge(u64),
    #[error("downloaded size mismatch: expected {expected}, got {actual}")]
    SizeMismatch { expected: u64, actual: u64 },
    #[error("SHA-256 mismatch for {name}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        name: String,
        expected: String,
        actual: String,
    },
    #[error("invalid release version: {0}")]
    BadVersion(String),
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("zip error: {0}")]
    Zip(String),
    #[error("could not locate current executable: {0}")]
    CurrentExe(String),
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    size: u64,
    browser_download_url: String,
}

/// True when running inside a Flatpak sandbox (`FLATPAK_ID` or `container=flatpak`).
pub fn is_flatpak_install() -> bool {
    if env::var_os("FLATPAK_ID").is_some() {
        return true;
    }
    env::var("container").is_some_and(|v| v.eq_ignore_ascii_case("flatpak"))
}

/// The AppImage this process runs from: the file to start or replace, as
/// the running executable is in a mount that goes with the process.
pub fn appimage_path() -> Option<PathBuf> {
    let named = |name| env::var_os(name).map(PathBuf::from);
    appimage_of(
        &std::env::current_exe().ok()?,
        named("APPIMAGE")?,
        &named("APPDIR")?,
    )
}

/// `appimage`, when `exe` lies in its mount `app_dir`. Every program an
/// AppImage starts inherits both names, so on their own they may be another
/// app's.
fn appimage_of(exe: &Path, appimage: PathBuf, app_dir: &Path) -> Option<PathBuf> {
    let app_dir = app_dir.canonicalize().ok()?;
    exe.starts_with(app_dir).then_some(appimage)
}

/// Which install shape we are updating.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "variants are selected per target OS; all used in tests"
    )
)]
enum InstallKind {
    LinuxBinary,
    LinuxAppImage,
    WindowsExe,
}

impl InstallKind {
    fn detect() -> Result<Self, UpdateError> {
        if is_flatpak_install() {
            return Err(UpdateError::Flatpak);
        }
        #[cfg(target_os = "windows")]
        {
            Ok(Self::WindowsExe)
        }
        #[cfg(target_os = "linux")]
        {
            if appimage_path().is_some() {
                Ok(Self::LinuxAppImage)
            } else {
                Ok(Self::LinuxBinary)
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            Err(UpdateError::Unsupported)
        }
    }

    fn asset_suffix(self) -> &'static str {
        match self {
            Self::LinuxBinary => "-linux-amd64.zip",
            Self::LinuxAppImage => ".AppImage.zip",
            Self::WindowsExe => "-windows-amd64.zip",
        }
    }

    fn pick_asset(self, assets: &[GhAsset]) -> Option<&GhAsset> {
        let suffix = self.asset_suffix();
        assets.iter().find(|a| a.name.ends_with(suffix))
    }
}

/// Absolute path of the file that should be replaced for this install.
fn update_target_path(kind: InstallKind) -> Result<PathBuf, UpdateError> {
    match kind {
        InstallKind::LinuxAppImage => {
            appimage_path().ok_or_else(|| UpdateError::CurrentExe("not in an AppImage".into()))
        }
        InstallKind::LinuxBinary => {
            std::env::current_exe().map_err(|e| UpdateError::CurrentExe(e.to_string()))
        }
        InstallKind::WindowsExe => {
            let exe =
                std::env::current_exe().map_err(|e| UpdateError::CurrentExe(e.to_string()))?;
            Ok(windows_install_path(&exe)?)
        }
    }
}

/// Windows installs always land on `sqyre.exe` beside the running binary.
fn windows_install_path(current_exe: &Path) -> Result<PathBuf, UpdateError> {
    let parent = current_exe.parent().ok_or_else(|| {
        UpdateError::CurrentExe(format!(
            "executable has no parent directory: {}",
            current_exe.display()
        ))
    })?;
    Ok(parent.join(WINDOWS_EXE_NAME))
}

#[cfg(any(test, target_os = "windows"))]
fn path_file_name_eq_ignore_ascii_case(path: &Path, name: &str) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case(name))
}

#[cfg(target_os = "windows")]
fn sibling_dot_old(path: &Path) -> PathBuf {
    let mut old_os = path.as_os_str().to_owned();
    old_os.push(".old");
    PathBuf::from(old_os)
}

/// Hosts this updater will talk to. Checked on the initial URL *and* on every
/// redirect hop, so an allowed host cannot bounce a fetch off-allowlist.
const ALLOWED_URL_PREFIXES: &[&str] = &[
    "https://api.github.com/",
    "https://github.com/",
    "https://objects.githubusercontent.com/",
    "https://release-assets.githubusercontent.com/",
];

fn assert_allowed_download_url(url: &str) -> Result<(), UpdateError> {
    if ALLOWED_URL_PREFIXES.iter().any(|p| url.starts_with(p)) {
        Ok(())
    } else {
        Err(UpdateError::BadDownloadUrl(url.to_string()))
    }
}

/// Follow redirects manually so every hop is checked against the host
/// allowlist. `ureq` follows them internally by default, which would let an
/// allowed host bounce the download to an arbitrary origin.
fn get_allowlisted(
    url: &str,
    accept: &str,
) -> Result<ureq::http::Response<ureq::Body>, UpdateError> {
    let mut current = url.to_string();
    for _ in 0..MAX_REDIRECTS {
        assert_allowed_download_url(&current)?;
        let response = ureq::get(&current)
            .config()
            .max_redirects(0)
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_recv_response(Some(RESPONSE_TIMEOUT))
            .timeout_recv_body(Some(BODY_TIMEOUT))
            .build()
            .header("User-Agent", USER_AGENT)
            .header("Accept", accept)
            .call()
            .map_err(|e| UpdateError::Http(e.to_string()))?;
        let status = response.status().as_u16();
        if (300..400).contains(&status) {
            let location = response
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| {
                    UpdateError::Http(format!("status {status} with no Location for {current}"))
                })?;
            // Relative redirects stay on the already-approved host.
            current = match ureq::http::Uri::try_from(location) {
                Ok(uri) if uri.scheme().is_some() => location.to_string(),
                _ => return Err(UpdateError::BadDownloadUrl(location.to_string())),
            };
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(UpdateError::Http(format!(
                "status {} fetching {current}",
                response.status()
            )));
        }
        return Ok(response);
    }
    Err(UpdateError::Http(format!(
        "too many redirects fetching {url}"
    )))
}

/// Parse GNU `sha256sum` style lines (`<hex>  <name>` or `<hex> *<name>`).
fn parse_sha256sums(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let Some(name) = parts.next() else {
            continue;
        };
        let name = name.trim_start_matches('*');
        out.insert(name.to_string(), hash.to_ascii_lowercase());
    }
    out
}

fn sha256_hex_file(path: &Path) -> Result<String, UpdateError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(sha256_hex(hasher))
}

/// The finished hash in lowercase hex, as `sha256sum` prints it.
pub fn sha256_hex(hasher: Sha256) -> String {
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The release an update check should offer: newest non-draft when
/// `include_prerelease`, else the latest stable per GitHub.
fn fetch_candidate_release(include_prerelease: bool) -> Result<GhRelease, UpdateError> {
    if !include_prerelease {
        let body = http_get_string(API_LATEST, MAX_API_BYTES)?;
        return Ok(serde_json::from_str(&body)?);
    }
    let body = http_get_string(API_RELEASES, MAX_API_BYTES)?;
    let releases: Vec<GhRelease> = serde_json::from_str(&body)?;
    releases
        .into_iter()
        .find(|r| !r.draft)
        .ok_or(UpdateError::NoRelease)
}

/// Why the running copy, stamped `current`, cannot update itself.
pub fn unavailable(current: &str) -> Option<UpdateError> {
    if is_dev_build(current) {
        return Some(UpdateError::DevBuild(current.to_string()));
    }
    InstallKind::detect().err()
}

/// Query GitHub for the latest release and compare against `current` (embedded `SQYRE_VERSION`).
pub fn check_latest(current: &str, include_prerelease: bool) -> Result<UpdateStatus, UpdateError> {
    if let Some(why) = unavailable(current) {
        return Err(why);
    }
    let kind = InstallKind::detect()?;
    let _ = update_target_path(kind)?;

    let current_v =
        parse_release_version(current).ok_or_else(|| UpdateError::BadVersion(current.into()))?;

    let release = fetch_candidate_release(include_prerelease)?;
    let remote_v = parse_release_version(&release.tag_name)
        .ok_or_else(|| UpdateError::BadVersion(release.tag_name.clone()))?;

    if !version_newer(&remote_v, &current_v) {
        return Ok(UpdateStatus::UpToDate);
    }

    let asset = kind
        .pick_asset(&release.assets)
        .ok_or(UpdateError::NoMatchingAsset)?;
    if asset.size > MAX_ASSET_BYTES {
        return Err(UpdateError::AssetTooLarge(asset.size));
    }
    assert_allowed_download_url(&asset.browser_download_url)?;

    let sums_asset = release
        .assets
        .iter()
        .find(|a| a.name == CHECKSUMS_NAME)
        .ok_or(UpdateError::MissingChecksums)?;
    if sums_asset.size > MAX_CHECKSUMS_BYTES {
        return Err(UpdateError::AssetTooLarge(sums_asset.size));
    }
    assert_allowed_download_url(&sums_asset.browser_download_url)?;
    let sums_text = http_get_string(&sums_asset.browser_download_url, MAX_CHECKSUMS_BYTES)?;

    let sig_asset = release
        .assets
        .iter()
        .find(|a| a.name == CHECKSUMS_SIG_NAME)
        .ok_or(UpdateError::MissingChecksumSignature)?;
    if sig_asset.size > MAX_CHECKSUMS_SIG_BYTES {
        return Err(UpdateError::AssetTooLarge(sig_asset.size));
    }
    assert_allowed_download_url(&sig_asset.browser_download_url)?;
    let sig_bytes = http_get_bytes(&sig_asset.browser_download_url, MAX_CHECKSUMS_SIG_BYTES)?;
    let key = embedded_verifying_key()?;
    let manifest = sign::manifest_message(strip_v(&release.tag_name), sums_text.as_bytes());
    sign::verify(&manifest, &sig_bytes, &key)?;

    let sums = parse_sha256sums(&sums_text);
    let sha256 = sums
        .get(&asset.name)
        .cloned()
        .ok_or_else(|| UpdateError::MissingAssetChecksum(asset.name.clone()))?;

    let changelog_asset = release
        .assets
        .iter()
        .find(|a| a.name == CHANGELOG_NAME)
        .ok_or(UpdateError::MissingChangelog)?;
    if changelog_asset.size > MAX_CHANGELOG_BYTES {
        return Err(UpdateError::AssetTooLarge(changelog_asset.size));
    }
    let changelog = http_get_bytes(&changelog_asset.browser_download_url, MAX_CHANGELOG_BYTES)?;
    let changelog = verified_changelog(changelog, &sums)?;

    Ok(UpdateStatus::Available {
        changelog,
        version: strip_v(&release.tag_name).to_string(),
        asset: ReleaseAsset {
            name: asset.name.clone(),
            url: asset.browser_download_url.clone(),
            size: asset.size,
            sha256,
        },
    })
}

/// The changelog as text, once it is the file the signed checksums name.
fn verified_changelog(
    bytes: Vec<u8>,
    sums: &HashMap<String, String>,
) -> Result<String, UpdateError> {
    let expected = sums
        .get(CHANGELOG_NAME)
        .ok_or_else(|| UpdateError::MissingAssetChecksum(CHANGELOG_NAME.into()))?;
    let actual = pinned::digest(&bytes);
    if actual != *expected {
        return Err(UpdateError::ChecksumMismatch {
            name: CHANGELOG_NAME.into(),
            expected: expected.clone(),
            actual,
        });
    }
    String::from_utf8(bytes)
        .map_err(|e| UpdateError::Http(format!("{CHANGELOG_NAME} not UTF-8: {e}")))
}

/// Download `asset` zip, verify size + SHA-256, extract the single payload file.
pub fn download_and_stage(asset: &ReleaseAsset) -> Result<StagedUpdate, UpdateError> {
    let kind = InstallKind::detect()?;
    let target_path = update_target_path(kind)?;

    if asset.size > MAX_ASSET_BYTES {
        return Err(UpdateError::AssetTooLarge(asset.size));
    }
    assert_allowed_download_url(&asset.url)?;

    let tmp_dir = tempfile::tempdir()?;
    let zip_path = tmp_dir.path().join(&asset.name);
    let downloaded = http_download(&asset.url, &zip_path, MAX_ASSET_BYTES)?;
    if downloaded != asset.size {
        return Err(UpdateError::SizeMismatch {
            expected: asset.size,
            actual: downloaded,
        });
    }
    let actual = sha256_hex_file(&zip_path)?;
    if actual != asset.sha256 {
        return Err(UpdateError::ChecksumMismatch {
            name: asset.name.clone(),
            expected: asset.sha256.clone(),
            actual,
        });
    }

    let extracted = extract_single_file(&zip_path, tmp_dir.path())?;
    // Keep the payload inside the private temp dir (0700, unpredictable name)
    // instead of moving it to a guessable path in the shared temp directory.
    let _ = fs::remove_file(&zip_path);
    let staged_sha256 = sha256_hex_file(&extracted)?;

    Ok(StagedUpdate {
        staged_path: extracted,
        target_path,
        staged_sha256,
        _staging: tmp_dir,
    })
}

/// Atomically replace the running install with `staged`.
///
/// Re-hashes the staged payload first: it was verified at download time, and
/// this closes the window between staging and install. Returns what to
/// [`restart`].
pub fn apply(staged: StagedUpdate) -> Result<PathBuf, UpdateError> {
    let actual = sha256_hex_file(&staged.staged_path)?;
    if actual != staged.staged_sha256 {
        return Err(UpdateError::ChecksumMismatch {
            name: staged.staged_path.display().to_string(),
            expected: staged.staged_sha256.clone(),
            actual,
        });
    }

    #[cfg(target_os = "windows")]
    {
        apply_windows(&staged.staged_path, &staged.target_path)?;
        Ok(staged.target_path)
    }
    #[cfg(unix)]
    {
        apply_unix(&staged.staged_path, &staged.target_path)?;
        Ok(staged.target_path)
    }
    #[cfg(not(any(target_os = "windows", unix)))]
    {
        let _ = staged;
        Err(UpdateError::Unsupported)
    }
}

/// Remove leftover `*.old` next to the executable (Windows self-replace residue).
pub fn cleanup_stale_update() {
    #[cfg(target_os = "windows")]
    {
        if let Ok(exe) = std::env::current_exe() {
            let _ = fs::remove_file(sibling_dot_old(&exe));
            if let Some(dir) = exe.parent() {
                let _ = fs::remove_file(sibling_dot_old(&dir.join(WINDOWS_EXE_NAME)));
                // Versioned download renamed aside when installing as sqyre.exe.
                if let Ok(entries) = fs::read_dir(dir) {
                    for entry in entries.flatten() {
                        let name = entry.file_name();
                        let Some(s) = name.to_str() else {
                            continue;
                        };
                        if s.starts_with(BINARY_NAME) && s.ends_with(".old") {
                            let _ = fs::remove_file(entry.path());
                        }
                    }
                }
            }
        }
    }
}

/// Re-exec (Unix) or spawn + exit (Windows) the installed binary. Does not return on success.
///
/// `launch` is what [`apply`] returned: the running file was replaced, so
/// Linux now names it "… (deleted)". Caller must drop the single-instance
/// lock first.
pub fn restart(launch: &Path) -> Result<(), UpdateError> {
    let args: Vec<String> = std::env::args().skip(1).collect();

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = Command::new(launch).args(&args).exec();
        Err(UpdateError::Io(err))
    }
    #[cfg(target_os = "windows")]
    {
        Command::new(launch)
            .args(&args)
            .spawn()
            .map_err(UpdateError::Io)?;
        std::process::exit(0);
    }
    #[cfg(not(any(unix, target_os = "windows")))]
    {
        let _ = (launch, args);
        Err(UpdateError::Unsupported)
    }
}

fn http_get_string(url: &str, max_bytes: u64) -> Result<String, UpdateError> {
    let buf = http_get_bytes_with_accept(url, max_bytes, "application/vnd.github+json")?;
    String::from_utf8(buf).map_err(|e| UpdateError::Http(format!("response not UTF-8: {e}")))
}

fn http_get_bytes(url: &str, max_bytes: u64) -> Result<Vec<u8>, UpdateError> {
    http_get_bytes_with_accept(url, max_bytes, "application/octet-stream")
}

fn http_get_bytes_with_accept(
    url: &str,
    max_bytes: u64,
    accept: &str,
) -> Result<Vec<u8>, UpdateError> {
    let response = get_allowlisted(url, accept)?;
    let mut reader = response.into_body().into_reader();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        let n = reader
            .read(&mut chunk)
            .map_err(|e| UpdateError::Http(e.to_string()))?;
        if n == 0 {
            break;
        }
        if (buf.len() as u64).saturating_add(n as u64) > max_bytes {
            return Err(UpdateError::AssetTooLarge(max_bytes.saturating_add(1)));
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Ok(buf)
}

fn http_download(url: &str, dest: &Path, max_bytes: u64) -> Result<u64, UpdateError> {
    let response = get_allowlisted(url, "application/octet-stream")?;
    let mut file = File::create(dest)?;
    let mut reader = response.into_body().into_reader();
    let mut total = 0u64;
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = reader
            .read(&mut chunk)
            .map_err(|e| UpdateError::Http(e.to_string()))?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > max_bytes {
            let _ = fs::remove_file(dest);
            return Err(UpdateError::AssetTooLarge(total));
        }
        file.write_all(&chunk[..n])?;
    }
    file.flush()?;
    Ok(total)
}

fn extract_single_file(zip_path: &Path, out_dir: &Path) -> Result<PathBuf, UpdateError> {
    let file = File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| UpdateError::Zip(e.to_string()))?;
    if archive.len() > 8 {
        return Err(UpdateError::Zip(format!(
            "unexpected entry count {}",
            archive.len()
        )));
    }
    let mut chosen = None;
    for i in 0..archive.len() {
        let entry = archive
            .by_index_with_options(
                i,
                zip::read::ZipReadOptions::new().enforce_header_consistency(true),
            )
            .map_err(|e| UpdateError::Zip(e.to_string()))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry
            .enclosed_name()
            .map(|p| p.to_path_buf())
            .ok_or_else(|| UpdateError::Zip("unsafe zip path".into()))?;
        if entry.size() > MAX_ASSET_BYTES {
            return Err(UpdateError::AssetTooLarge(entry.size()));
        }
        chosen = Some((i, name));
        break;
    }
    let (idx, name) = chosen.ok_or_else(|| UpdateError::Zip("empty zip".into()))?;
    let out_name = name
        .file_name()
        .map(|n| n.to_owned())
        .unwrap_or_else(|| name.as_os_str().to_owned());
    let out_path = out_dir.join(out_name);
    {
        let mut entry = archive
            .by_index_with_options(
                idx,
                zip::read::ZipReadOptions::new().enforce_header_consistency(true),
            )
            .map_err(|e| UpdateError::Zip(e.to_string()))?;
        let mut out = File::create(&out_path)?;
        io::copy(&mut entry, &mut out)?;
        out.flush()?;
    }
    Ok(out_path)
}

#[cfg(unix)]
fn apply_unix(staged: &Path, target: &Path) -> Result<(), UpdateError> {
    use std::os::unix::fs::PermissionsExt;

    let parent = target
        .parent()
        .ok_or_else(|| UpdateError::Io(io::Error::other("target has no parent")))?;
    let new_path = parent.join(format!(
        "{}.new",
        target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(BINARY_NAME)
    ));
    let replaced = fs::copy(staged, &new_path)
        .and_then(|_| fs::set_permissions(&new_path, fs::Permissions::from_mode(0o755)))
        .and_then(|()| fs::rename(&new_path, target));
    if let Err(error) = replaced {
        // A full disk leaves no half-copied file beside the install.
        let _ = fs::remove_file(&new_path);
        return Err(UpdateError::Io(error));
    }
    let _ = fs::remove_file(staged);
    Ok(())
}

#[cfg(target_os = "windows")]
fn apply_windows(staged: &Path, target: &Path) -> Result<(), UpdateError> {
    let old_path = sibling_dot_old(target);
    let _ = fs::remove_file(&old_path);
    if target.exists() {
        fs::rename(target, &old_path)?;
    }
    if let Err(_e) = fs::rename(staged, target) {
        if let Err(copy_err) = fs::copy(staged, target) {
            if old_path.exists() {
                let _ = fs::rename(&old_path, target);
            }
            return Err(UpdateError::Io(copy_err));
        }
        let _ = fs::remove_file(staged);
    }
    // Release zip uses a versioned name; move the running file aside so the
    // install is just sqyre.exe after restart + cleanup.
    // Only when installing beside the runner: never move an unrelated exe aside.
    if let Ok(current) = std::env::current_exe() {
        if current.parent() == target.parent()
            && !path_file_name_eq_ignore_ascii_case(&current, WINDOWS_EXE_NAME)
        {
            let runner_old = sibling_dot_old(&current);
            let _ = fs::remove_file(&runner_old);
            let _ = fs::rename(&current, &runner_old);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_appimage_is_ours_only_when_we_run_from_its_mount() {
        let dir = tempfile::tempdir().unwrap();
        let mount = dir.path().canonicalize().unwrap().join("mount");
        fs::create_dir(&mount).unwrap();
        let file = PathBuf::from("/apps/Some.AppImage");
        let of = |exe: &Path| appimage_of(exe, file.clone(), &mount);
        assert_eq!(of(&mount.join("usr/bin/sqyre")), Some(file.clone()));
        assert_eq!(of(Path::new("/opt/sqyre")), None, "another app's");
        let gone = dir.path().join("gone");
        assert_eq!(appimage_of(&gone.join("sqyre"), file.clone(), &gone), None);
    }

    #[test]
    fn install_kind_suffixes() {
        assert_eq!(InstallKind::LinuxBinary.asset_suffix(), "-linux-amd64.zip");
        assert_eq!(InstallKind::LinuxAppImage.asset_suffix(), ".AppImage.zip");
        assert_eq!(InstallKind::WindowsExe.asset_suffix(), "-windows-amd64.zip");
    }

    #[test]
    fn flatpak_update_error_mentions_flatpak_update() {
        let msg = UpdateError::Flatpak.to_string();
        assert!(msg.contains("flatpak update"), "{msg}");
    }

    #[test]
    fn a_changelog_the_signed_checksums_do_not_name_is_refused() {
        let notes = b"## 3.1\n".to_vec();
        let hash = sha256_hex(Sha256::new_with_prefix(&notes));
        let sums = parse_sha256sums(&format!("{hash}  CHANGELOG.md\n"));
        assert_eq!(verified_changelog(notes, &sums).unwrap(), "## 3.1\n");
        assert!(matches!(
            verified_changelog(b"## 3.2\n".to_vec(), &sums),
            Err(UpdateError::ChecksumMismatch { .. })
        ));
        assert!(matches!(
            verified_changelog(b"## 3.1\n".to_vec(), &HashMap::new()),
            Err(UpdateError::MissingAssetChecksum(_))
        ));
    }

    #[test]
    fn pick_asset_by_suffix() {
        let assets = vec![
            GhAsset {
                name: "sqyre-v3.0.1-linux-amd64.zip".into(),
                size: 1,
                browser_download_url: "https://example/linux".into(),
            },
            GhAsset {
                name: "Sqyre-v3.0.1-x86_64.AppImage.zip".into(),
                size: 2,
                browser_download_url: "https://example/appimage".into(),
            },
            GhAsset {
                name: "sqyre-v3.0.1-windows-amd64.zip".into(),
                size: 3,
                browser_download_url: "https://example/win".into(),
            },
        ];
        assert_eq!(
            InstallKind::LinuxBinary
                .pick_asset(&assets)
                .map(|a| a.name.as_str()),
            Some("sqyre-v3.0.1-linux-amd64.zip")
        );
        assert_eq!(
            InstallKind::LinuxAppImage
                .pick_asset(&assets)
                .map(|a| a.name.as_str()),
            Some("Sqyre-v3.0.1-x86_64.AppImage.zip")
        );
        assert_eq!(
            InstallKind::WindowsExe
                .pick_asset(&assets)
                .map(|a| a.name.as_str()),
            Some("sqyre-v3.0.1-windows-amd64.zip")
        );
    }

    #[test]
    fn parse_sha256sums_gnu_format() {
        let text = "\
# comment
abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789  sqyre-v1-linux-amd64.zip
fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210 *Sqyre.AppImage.zip
";
        let map = parse_sha256sums(text);
        assert_eq!(
            map.get("sqyre-v1-linux-amd64.zip").map(String::as_str),
            Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789")
        );
        assert_eq!(
            map.get("Sqyre.AppImage.zip").map(String::as_str),
            Some("fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210")
        );
    }

    #[test]
    fn assert_allowed_download_url_accepts_github() {
        assert!(assert_allowed_download_url(
            "https://github.com/luhrMan/Squire/releases/download/v1/a.zip"
        )
        .is_ok());
        assert!(assert_allowed_download_url("https://evil.example/a.zip").is_err());
    }

    #[test]
    fn allowlist_covers_api_and_asset_hosts() {
        for url in [
            "https://api.github.com/repos/luhrMan/Sqyre/releases/latest",
            "https://objects.githubusercontent.com/x",
            "https://release-assets.githubusercontent.com/x",
        ] {
            assert!(assert_allowed_download_url(url).is_ok(), "{url}");
        }
        // A lookalike host must not pass the prefix check.
        for url in [
            "https://github.com.evil.example/a.zip",
            "http://github.com/a.zip",
            "https://raw.githubusercontent.com/a.zip",
        ] {
            assert!(assert_allowed_download_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn apply_rejects_staged_payload_swapped_after_download() {
        let staging = tempfile::tempdir().unwrap();
        let payload = staging.path().join(BINARY_NAME);
        fs::write(&payload, b"good").unwrap();
        let staged_sha256 = sha256_hex_file(&payload).unwrap();

        let target_dir = tempfile::tempdir().unwrap();
        let target = target_dir.path().join(BINARY_NAME);
        fs::write(&target, b"original").unwrap();

        // Attacker replaces the staged file between staging and apply.
        fs::write(&payload, b"evil").unwrap();

        let err = apply(StagedUpdate {
            staged_path: payload,
            target_path: target.clone(),
            staged_sha256,
            _staging: staging,
        })
        .unwrap_err();

        assert!(
            matches!(err, UpdateError::ChecksumMismatch { .. }),
            "expected checksum mismatch, got {err:?}"
        );
        // Install must be untouched.
        assert_eq!(fs::read(&target).unwrap(), b"original");
    }

    #[test]
    fn apply_installs_untampered_payload() {
        let staging = tempfile::tempdir().unwrap();
        let payload = staging.path().join(BINARY_NAME);
        fs::write(&payload, b"new-build").unwrap();
        let staged_sha256 = sha256_hex_file(&payload).unwrap();

        let target_dir = tempfile::tempdir().unwrap();
        let target = target_dir.path().join(BINARY_NAME);
        fs::write(&target, b"original").unwrap();

        apply(StagedUpdate {
            staged_path: payload,
            target_path: target.clone(),
            staged_sha256,
            _staging: staging,
        })
        .unwrap();

        assert_eq!(fs::read(&target).unwrap(), b"new-build");
        // The running exe lives elsewhere, so it must not be renamed aside.
        assert!(std::env::current_exe().unwrap().exists());
    }

    #[test]
    fn windows_install_path_is_sqyre_exe() {
        let versioned = PathBuf::from("/tmp/Downloads/sqyre-v3.0.1-windows-amd64.exe");
        assert_eq!(
            windows_install_path(&versioned).unwrap(),
            PathBuf::from("/tmp/Downloads/sqyre.exe")
        );
        let already = PathBuf::from("/opt/Sqyre/sqyre.exe");
        assert_eq!(
            windows_install_path(&already).unwrap(),
            PathBuf::from("/opt/Sqyre/sqyre.exe")
        );
        assert!(path_file_name_eq_ignore_ascii_case(
            Path::new("/opt/Sqyre/Sqyre.EXE"),
            WINDOWS_EXE_NAME
        ));
    }

    #[test]
    fn extract_single_file_from_zip() {
        let dir = tempfile::tempdir().unwrap();
        let zip_path = dir.path().join("payload.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("sqyre-v1-linux-amd64", opts).unwrap();
            zip.write_all(b"#!/bin/sqyre\n").unwrap();
            zip.finish().unwrap();
        }
        let out = extract_single_file(&zip_path, dir.path()).unwrap();
        assert_eq!(fs::read(&out).unwrap(), b"#!/bin/sqyre\n");
        assert_eq!(
            out.file_name().and_then(|n| n.to_str()),
            Some("sqyre-v1-linux-amd64")
        );
    }
}

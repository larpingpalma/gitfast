use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde::Deserialize;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MARKER_FILE: &str = ".gitfast-managed-install";
const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/larpingpalma/gitfast/releases/latest";

/// Information about a newer release available on GitHub Releases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub tag: String,
    pub notes: String,
    pub asset_name: String,
    pub download_url: String,
    pub asset_size: u64,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

/// Returns `true` only when `gitfast` was installed by the setup wizard
/// (marker file `.gitfast-managed-install` sits alongside the executable).
pub fn is_managed_install() -> bool {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join(MARKER_FILE).is_file()))
        .unwrap_or(false)
}

/// Parse a SemVer triple `(major, minor, patch)` from tags like `"v0.2.0"` or `"0.2.0"`.
pub fn parse_semver(version: &str) -> Option<(u64, u64, u64)> {
    let stripped = version.trim().trim_start_matches(['v', 'V']);
    let core = stripped.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Return `true` if `latest` is strictly newer than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Pick the exact setup-wizard installer asset for the given OS and architecture.
pub fn select_installer_asset<'a>(
    assets: &'a [ReleaseAsset],
    os: &str,
    arch: &str,
) -> Option<&'a ReleaseAsset> {
    let find_matching = |patterns: &[(&str, &str)]| -> Option<&'a ReleaseAsset> {
        for &(prefix, suffix) in patterns {
            if let Some(found) = assets.iter().find(|a| {
                let lower = a.name.to_ascii_lowercase();
                lower.starts_with(prefix) && lower.ends_with(suffix)
            }) {
                return Some(found);
            }
        }
        None
    };

    match (os, arch) {
        ("windows", "x86_64") => find_matching(&[
            ("gitfast-setup-", "-windows-x64.exe"),
            ("gitfast-setup-", "-x64.exe"),
        ]),
        ("linux", "x86_64") => find_matching(&[
            ("gitfast-setup-", "-linux-x64.appimage"),
            ("gitfast-setup-", "-linux-x64"),
        ]),
        ("macos", "aarch64") => find_matching(&[
            ("gitfast-setup-", "-macos-arm64.dmg"),
            ("gitfast-setup-", "-macos-arm64"),
        ]),
        ("macos", "x86_64") => find_matching(&[
            ("gitfast-setup-", "-macos-x64.dmg"),
            ("gitfast-setup-", "-macos-x64"),
        ]),
        _ => None,
    }
}

fn curl_program() -> &'static str {
    #[cfg(windows)]
    {
        "curl.exe"
    }
    #[cfg(not(windows))]
    {
        "curl"
    }
}

fn new_curl_command() -> Command {
    let mut cmd = Command::new(curl_program());
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// Check GitHub Releases for a newer version matching the current OS installer.
pub fn check_for_update() -> Result<Option<UpdateInfo>, String> {
    let user_agent = format!("gitfast/{CURRENT_VERSION}");
    let output = new_curl_command()
        .args([
            "-fsSL",
            "--max-time",
            "12",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            &format!("User-Agent: {user_agent}"),
            LATEST_RELEASE_API,
        ])
        .output()
        .map_err(|e| format!("Failed to invoke curl for update check: {e}"))?;

    if !output.status.success() {
        return Err(format!(
            "Update check failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    let release: GitHubRelease = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Failed to parse release metadata: {e}"))?;

    if !is_newer_version(CURRENT_VERSION, &release.tag_name) {
        return Ok(None);
    }

    let Some(asset) = select_installer_asset(&release.assets, env::consts::OS, env::consts::ARCH)
    else {
        return Ok(None);
    };

    let version = release.tag_name.trim_start_matches(['v', 'V']).to_string();

    Ok(Some(UpdateInfo {
        version,
        tag: release.tag_name,
        notes: release.body,
        asset_name: asset.name.clone(),
        download_url: asset.browser_download_url.clone(),
        asset_size: asset.size,
    }))
}

/// Download the matching OS setup installer to a temporary path and launch it in update mode.
pub fn download_and_launch_installer(info: &UpdateInfo) -> Result<(), String> {
    let temp_dir = env::temp_dir().join("gitfast-update");
    fs::create_dir_all(&temp_dir)
        .map_err(|e| format!("Failed to create temporary update directory: {e}"))?;

    let dest: PathBuf = temp_dir.join(&info.asset_name);
    let _ = fs::remove_file(&dest);

    let user_agent = format!("gitfast/{CURRENT_VERSION}");
    let dest_str = dest.to_string_lossy().into_owned();
    let output = new_curl_command()
        .args([
            "-fsSL",
            "--max-time",
            "300",
            "-H",
            &format!("User-Agent: {user_agent}"),
            "-o",
            &dest_str,
            &info.download_url,
        ])
        .output()
        .map_err(|e| format!("Failed to download update installer: {e}"))?;

    if !output.status.success() {
        return Err(format!(
            "Failed to download {}: {}",
            info.asset_name,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    let meta = fs::metadata(&dest).map_err(|e| format!("Downloaded installer missing: {e}"))?;
    if meta.len() == 0 {
        return Err("Downloaded installer file was empty".to_string());
    }

    launch_downloaded_installer(&dest)
}

#[cfg(target_os = "windows")]
fn launch_downloaded_installer(installer_path: &PathBuf) -> Result<(), String> {
    // Windows installer is built with NSIS: `/S` performs a silent upgrade
    // and `/LAUNCH` instructs `.onInstSuccess` to relaunch gitfast once finished.
    Command::new(installer_path)
        .args(["/S", "/LAUNCH"])
        .spawn()
        .map_err(|e| format!("Failed to launch update installer: {e}"))?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn launch_downloaded_installer(installer_path: &PathBuf) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = fs::metadata(installer_path)
        .map_err(|e| format!("Failed to stat downloaded installer: {e}"))?
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(installer_path, perms)
        .map_err(|e| format!("Failed to chmod downloaded installer: {e}"))?;

    Command::new(installer_path)
        .arg("--auto-update")
        .spawn()
        .map_err(|e| format!("Failed to launch update installer: {e}"))?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn launch_downloaded_installer(installer_path: &PathBuf) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let lower = installer_path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    if lower.ends_with(".dmg") {
        let mount_point = env::temp_dir().join("gitfast-update-mount");
        let _ = fs::create_dir_all(&mount_point);
        let status = Command::new("hdiutil")
            .args([
                "attach",
                "-nobrowse",
                "-quiet",
                "-mountpoint",
                &mount_point.to_string_lossy(),
                &installer_path.to_string_lossy(),
            ])
            .status()
            .map_err(|e| format!("Failed to mount DMG installer: {e}"))?;
        if !status.success() {
            return Err("Failed to mount downloaded DMG installer".to_string());
        }
        let app_bin = mount_point
            .join("gitfast-setup.app")
            .join("Contents")
            .join("MacOS")
            .join("gitfast-setup");
        Command::new(&app_bin)
            .arg("--auto-update")
            .spawn()
            .map_err(|e| format!("Failed to launch macOS setup wizard: {e}"))?;
        return Ok(());
    }

    let mut perms = fs::metadata(installer_path)
        .map_err(|e| format!("Failed to stat downloaded installer: {e}"))?
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(installer_path, perms)
        .map_err(|e| format!("Failed to chmod downloaded installer: {e}"))?;

    Command::new(installer_path)
        .arg("--auto-update")
        .spawn()
        .map_err(|e| format!("Failed to launch update installer: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions_accurately() {
        assert_eq!(parse_semver("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_semver("1.4.2-rc1"), Some((1, 4, 2)));
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.1.0", "v0.1.1"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.3.0", "v0.2.9"));
    }

    #[test]
    fn selects_correct_installer_asset_per_platform() {
        let assets = vec![
            ReleaseAsset {
                name: "gitfast-setup-0.2.0-windows-x64.exe".to_string(),
                browser_download_url: "https://example.com/win".to_string(),
                size: 4_000_000,
            },
            ReleaseAsset {
                name: "gitfast-setup-0.2.0-linux-x64.AppImage".to_string(),
                browser_download_url: "https://example.com/linux".to_string(),
                size: 5_000_000,
            },
            ReleaseAsset {
                name: "gitfast-setup-0.2.0-macos-arm64.dmg".to_string(),
                browser_download_url: "https://example.com/mac-arm".to_string(),
                size: 5_000_000,
            },
            ReleaseAsset {
                name: "gitfast-setup-0.2.0-macos-x64.dmg".to_string(),
                browser_download_url: "https://example.com/mac-x64".to_string(),
                size: 5_000_000,
            },
            ReleaseAsset {
                name: "gitfast-0.2.0-linux-x64.AppImage".to_string(),
                browser_download_url: "https://example.com/linux-portable".to_string(),
                size: 5_000_000,
            },
        ];

        assert_eq!(
            select_installer_asset(&assets, "windows", "x86_64")
                .unwrap()
                .name,
            "gitfast-setup-0.2.0-windows-x64.exe"
        );
        assert_eq!(
            select_installer_asset(&assets, "linux", "x86_64")
                .unwrap()
                .name,
            "gitfast-setup-0.2.0-linux-x64.AppImage"
        );
        assert_eq!(
            select_installer_asset(&assets, "macos", "aarch64")
                .unwrap()
                .name,
            "gitfast-setup-0.2.0-macos-arm64.dmg"
        );
        assert_eq!(
            select_installer_asset(&assets, "macos", "x86_64")
                .unwrap()
                .name,
            "gitfast-setup-0.2.0-macos-x64.dmg"
        );
    }
}

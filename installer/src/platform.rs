use std::env;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use flate2::read::ZlibDecoder;
use serde::{Deserialize, Serialize};

pub const APP_NAME: &str = "gitfast";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MARKER_FILE: &str = ".gitfast-managed-install";

static PAYLOAD_ZLIB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gitfast.payload.zlib"));
pub static ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");
#[cfg(target_os = "windows")]
static ICON_ICO: &[u8] = include_bytes!("../../assets/icon.ico");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallMarker {
    pub version: String,
    pub installer: String,
    pub platform: String,
}

#[derive(Debug, Clone)]
pub struct InstallConfig {
    pub create_desktop_shortcut: bool,
    pub add_to_path: bool,
    pub launch_after: bool,
}

impl Default for InstallConfig {
    fn default() -> Self {
        Self {
            create_desktop_shortcut: true,
            add_to_path: true,
            launch_after: true,
        }
    }
}

pub fn default_install_dir() -> Result<PathBuf, String> {
    #[cfg(target_os = "windows")]
    {
        let local = env::var_os("LOCALAPPDATA")
            .ok_or_else(|| "LOCALAPPDATA environment variable is not set".to_string())?;
        Ok(PathBuf::from(local).join("Programs").join(APP_NAME))
    }

    #[cfg(target_os = "linux")]
    {
        let base = dirs::data_local_dir()
            .ok_or_else(|| "Could not locate XDG data directory".to_string())?;
        Ok(base.join(APP_NAME))
    }

    #[cfg(target_os = "macos")]
    {
        let home = dirs::home_dir().ok_or_else(|| "Could not locate home directory".to_string())?;
        Ok(home.join("Applications").join("gitfast.app"))
    }
}

pub fn installed_binary_path(dir: &Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        dir.join("gitfast.exe")
    }
    #[cfg(target_os = "linux")]
    {
        dir.join("gitfast")
    }
    #[cfg(target_os = "macos")]
    {
        dir.join("Contents").join("MacOS").join("gitfast")
    }
}

pub fn existing_installed_version() -> Option<String> {
    let dir = default_install_dir().ok()?;
    let bin = installed_binary_path(&dir);
    let marker_path = bin.parent()?.join(MARKER_FILE);
    let text = fs::read_to_string(marker_path).ok()?;
    let marker: InstallMarker = serde_json::from_str(&text).ok()?;
    Some(marker.version)
}

pub fn launch_installed_app() -> Result<(), String> {
    let dir = default_install_dir()?;
    let bin = installed_binary_path(&dir);

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Failed to launch gitfast.app: {e}"))?;
        let _ = bin;
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    {
        Command::new(&bin)
            .spawn()
            .map_err(|e| format!("Failed to launch {}: {e}", bin.display()))?;
        Ok(())
    }
}

pub fn perform_install<F>(cfg: &InstallConfig, mut on_progress: F) -> Result<PathBuf, String>
where
    F: FnMut(f32, &str),
{
    let dir = default_install_dir()?;
    on_progress(0.12, "Decompressing gitfast binary…");

    let mut decoder = ZlibDecoder::new(PAYLOAD_ZLIB);
    let mut bin_bytes = Vec::new();
    decoder
        .read_to_end(&mut bin_bytes)
        .map_err(|e| format!("Failed to decompress payload: {e}"))?;

    on_progress(0.40, "Writing application files…");

    let target_bin = installed_binary_path(&dir);
    if let Some(parent) = target_bin.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create installation directory: {e}"))?;
    }

    // Retry briefly in case gitfast is still shutting down during an in-app auto-update.
    write_with_retry(&target_bin, &bin_bytes)?;

    #[cfg(unix)]
    set_executable(&target_bin)?;

    // Write install marker right beside the binary so gitfast enables automatic update checks.
    let marker = InstallMarker {
        version: APP_VERSION.to_string(),
        installer: "setup-wizard".to_string(),
        platform: env::consts::OS.to_string(),
    };
    let marker_json = serde_json::to_string_pretty(&marker)
        .map_err(|e| format!("Failed to serialize install marker: {e}"))?;
    if let Some(parent) = target_bin.parent() {
        fs::write(parent.join(MARKER_FILE), marker_json)
            .map_err(|e| format!("Failed to write install marker: {e}"))?;
    }

    on_progress(0.68, "Creating shortcuts & launcher entries…");
    platform_post_install(&dir, &target_bin, bin_bytes.len(), cfg, &mut on_progress)?;

    on_progress(1.0, "Installation complete");
    Ok(target_bin)
}

pub fn perform_uninstall<F>(mut on_progress: F) -> Result<(), String>
where
    F: FnMut(f32, &str),
{
    let dir = default_install_dir()?;
    on_progress(0.25, "Removing shortcuts and PATH registration…");
    platform_uninstall(&dir, &mut on_progress)?;
    on_progress(1.0, "gitfast has been uninstalled");
    Ok(())
}

fn write_with_retry(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut last_err = None;
    for _ in 0..25 {
        match File::create(path).and_then(|mut f| f.write_all(bytes)) {
            Ok(()) => return Ok(()),
            Err(err) => {
                last_err = Some(err);
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
    Err(format!(
        "Could not write {} (please close running gitfast windows and retry): {}",
        path.display(),
        last_err.map(|e| e.to_string()).unwrap_or_default()
    ))
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = fs::metadata(path)
        .map_err(|e| format!("Failed to read permissions: {e}"))?
        .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).map_err(|e| format!("Failed to mark executable: {e}"))
}

// ---------------- Windows implementation ----------------

#[cfg(target_os = "windows")]
mod os_impl {
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::{env, fs};

    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

    use super::{APP_NAME, APP_VERSION, ICON_ICO, InstallConfig};

    const UNINSTALL_REG_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\gitfast";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const HWND_BROADCAST: isize = 0xffff;
    const WM_SETTINGCHANGE: u32 = 0x001A;
    const SMTO_ABORTIFHUNG: u32 = 0x0002;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SendMessageTimeoutW(
            hwnd: isize,
            msg: u32,
            wparam: usize,
            lparam: *const u16,
            flags: u32,
            timeout: u32,
            result: *mut usize,
        ) -> isize;
    }

    fn broadcast_env_change() {
        let env_wide: Vec<u16> = "Environment".encode_utf16().chain(Some(0)).collect();
        let mut res: usize = 0;
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                env_wide.as_ptr(),
                SMTO_ABORTIFHUNG,
                2000,
                &mut res,
            );
        }
    }

    fn start_menu_shortcut() -> Option<PathBuf> {
        Some(
            PathBuf::from(env::var_os("APPDATA")?)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("gitfast.lnk"),
        )
    }

    fn desktop_shortcut() -> Option<PathBuf> {
        Some(
            PathBuf::from(env::var_os("USERPROFILE")?)
                .join("Desktop")
                .join("gitfast.lnk"),
        )
    }

    fn create_shortcut(lnk: &Path, target: &Path, icon: &Path) -> Result<(), String> {
        if let Some(parent) = lnk.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create shortcut dir: {e}"))?;
        }
        let esc = |p: &Path| p.to_string_lossy().replace('\'', "''");
        let ps = format!(
            "$ws = New-Object -ComObject WScript.Shell; \
             $s = $ws.CreateShortcut('{}'); \
             $s.TargetPath = '{}'; \
             $s.WorkingDirectory = '{}'; \
             $s.IconLocation = '{}'; \
             $s.Description = 'Fast native Git desktop client'; \
             $s.Save()",
            esc(lnk),
            esc(target),
            esc(target.parent().unwrap_or(target)),
            esc(icon)
        );
        let status = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &ps,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| format!("Failed to create Windows shortcut: {e}"))?;
        if !status.success() {
            return Err(format!("Shortcut creation failed ({status})"));
        }
        Ok(())
    }

    fn add_to_path(dir: &Path) -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let env_key = hkcu
            .open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE)
            .map_err(|e| format!("Failed to open HKCU\\Environment: {e}"))?;
        let current: String = env_key.get_value("Path").unwrap_or_default();
        let dir_s = dir.to_string_lossy();
        if !current
            .split(';')
            .any(|p| p.trim().eq_ignore_ascii_case(dir_s.as_ref()))
        {
            let next = if current.trim().is_empty() {
                dir_s.into_owned()
            } else if current.ends_with(';') {
                format!("{current}{dir_s}")
            } else {
                format!("{current};{dir_s}")
            };
            env_key
                .set_value("Path", &next)
                .map_err(|e| format!("Failed to update PATH: {e}"))?;
            broadcast_env_change();
        }
        Ok(())
    }

    fn remove_from_path(dir: &Path) {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let Ok(env_key) = hkcu.open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE) else {
            return;
        };
        let Ok(current) = env_key.get_value::<String, _>("Path") else {
            return;
        };
        let dir_s = dir.to_string_lossy();
        let kept: Vec<&str> = current
            .split(';')
            .filter(|p| !p.trim().is_empty() && !p.trim().eq_ignore_ascii_case(dir_s.as_ref()))
            .collect();
        let _ = env_key.set_value("Path", &kept.join(";"));
        broadcast_env_change();
    }

    pub fn platform_post_install<F>(
        dir: &Path,
        target_bin: &Path,
        bin_len: usize,
        cfg: &InstallConfig,
        on_progress: &mut F,
    ) -> Result<(), String>
    where
        F: FnMut(f32, &str),
    {
        let icon_path = dir.join("icon.ico");
        fs::write(&icon_path, ICON_ICO).map_err(|e| format!("Failed to write icon.ico: {e}"))?;

        let uninstall_exe = dir.join("uninstall.exe");
        if let Ok(cur) = env::current_exe()
            && cur != uninstall_exe
        {
            let _ = fs::copy(&cur, &uninstall_exe);
        }

        if let Some(start_lnk) = start_menu_shortcut() {
            let _ = create_shortcut(&start_lnk, target_bin, &icon_path);
        }
        if cfg.create_desktop_shortcut
            && let Some(desk_lnk) = desktop_shortcut()
        {
            let _ = create_shortcut(&desk_lnk, target_bin, &icon_path);
        }

        on_progress(0.86, "Updating user PATH & registering uninstaller…");
        if cfg.add_to_path {
            let _ = add_to_path(dir);
        }

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok((key, _)) = hkcu.create_subkey(UNINSTALL_REG_KEY) {
            let uninstall_cmd = format!("\"{}\" --uninstall", uninstall_exe.display());
            let _ = key.set_value("DisplayName", &APP_NAME);
            let _ = key.set_value("DisplayVersion", &APP_VERSION);
            let _ = key.set_value("Publisher", &"larpingpalma");
            let _ = key.set_value("DisplayIcon", &target_bin.display().to_string());
            let _ = key.set_value("InstallLocation", &dir.display().to_string());
            let _ = key.set_value("UninstallString", &uninstall_cmd);
            let _ = key.set_value("NoModify", &1u32);
            let _ = key.set_value("NoRepair", &1u32);
            let _ = key.set_value("EstimatedSize", &((bin_len / 1024) as u32));
        }

        Ok(())
    }

    pub fn platform_uninstall<F>(dir: &Path, on_progress: &mut F) -> Result<(), String>
    where
        F: FnMut(f32, &str),
    {
        if let Some(lnk) = start_menu_shortcut() {
            let _ = fs::remove_file(lnk);
        }
        if let Some(lnk) = desktop_shortcut() {
            let _ = fs::remove_file(lnk);
        }
        remove_from_path(dir);

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(UNINSTALL_REG_KEY);

        on_progress(0.75, "Removing installed files…");
        let _ = fs::remove_file(dir.join("gitfast.exe"));
        let _ = fs::remove_file(dir.join("icon.ico"));
        let _ = fs::remove_file(dir.join(super::MARKER_FILE));

        let dir_s = dir.to_string_lossy().replace('"', "");
        let cleanup = format!("ping 127.0.0.1 -n 2 >nul & rmdir /s /q \"{dir_s}\"");
        let _ = Command::new("cmd.exe")
            .args(["/C", &cleanup])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        Ok(())
    }
}

// ---------------- Linux implementation ----------------

#[cfg(target_os = "linux")]
mod os_impl {
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};
    use std::{env, fs};

    use super::{ICON_PNG, InstallConfig, set_executable};

    fn local_bin_link() -> Option<PathBuf> {
        Some(dirs::home_dir()?.join(".local").join("bin").join("gitfast"))
    }

    fn desktop_entry_path() -> Option<PathBuf> {
        Some(
            dirs::data_local_dir()?
                .join("applications")
                .join("gitfast.desktop"),
        )
    }

    fn user_desktop_shortcut() -> Option<PathBuf> {
        Some(dirs::desktop_dir()?.join("gitfast.desktop"))
    }

    fn icon_install_path() -> Option<PathBuf> {
        Some(
            dirs::data_local_dir()?
                .join("icons")
                .join("hicolor")
                .join("256x256")
                .join("apps")
                .join("gitfast.png"),
        )
    }

    pub fn platform_post_install<F>(
        dir: &Path,
        target_bin: &Path,
        _bin_len: usize,
        cfg: &InstallConfig,
        on_progress: &mut F,
    ) -> Result<(), String>
    where
        F: FnMut(f32, &str),
    {
        if let Some(icon_dst) = icon_install_path() {
            if let Some(parent) = icon_dst.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(&icon_dst, ICON_PNG);
        }

        let desktop_contents = format!(
            "[Desktop Entry]\n\
             Name=gitfast\n\
             Comment=Fast native Git desktop client\n\
             Exec={} %f\n\
             Icon=gitfast\n\
             Terminal=false\n\
             Type=Application\n\
             Categories=Development;RevisionControl;\n",
            target_bin.display()
        );

        if let Some(app_desktop) = desktop_entry_path() {
            if let Some(parent) = app_desktop.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(&app_desktop, &desktop_contents);
        }

        if cfg.create_desktop_shortcut
            && let Some(desk) = user_desktop_shortcut()
        {
            let _ = fs::write(&desk, &desktop_contents);
            let _ = set_executable(&desk);
        }

        on_progress(0.86, "Linking ~/.local/bin/gitfast & uninstaller…");
        if cfg.add_to_path
            && let Some(link) = local_bin_link()
        {
            if let Some(parent) = link.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::remove_file(&link);
            let _ = symlink(target_bin, &link);
        }

        let uninstaller = dir.join("gitfast-uninstall");
        if let Ok(cur) = env::current_exe()
            && cur != uninstaller
        {
            if fs::copy(&cur, &uninstaller).is_ok() {
                let _ = set_executable(&uninstaller);
            }
        }

        Ok(())
    }

    pub fn platform_uninstall<F>(dir: &Path, on_progress: &mut F) -> Result<(), String>
    where
        F: FnMut(f32, &str),
    {
        if let Some(link) = local_bin_link() {
            let _ = fs::remove_file(link);
        }
        if let Some(entry) = desktop_entry_path() {
            let _ = fs::remove_file(entry);
        }
        if let Some(desk) = user_desktop_shortcut() {
            let _ = fs::remove_file(desk);
        }
        if let Some(icon) = icon_install_path() {
            let _ = fs::remove_file(icon);
        }
        on_progress(0.75, "Removing installed files…");
        let _ = fs::remove_dir_all(dir);
        Ok(())
    }
}

// ---------------- macOS implementation ----------------

#[cfg(target_os = "macos")]
mod os_impl {
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};
    use std::{env, fs};

    use super::{APP_VERSION, ICON_PNG, InstallConfig, set_executable};

    fn local_bin_link() -> Option<PathBuf> {
        Some(dirs::home_dir()?.join(".local").join("bin").join("gitfast"))
    }

    pub fn platform_post_install<F>(
        app_bundle: &Path,
        target_bin: &Path,
        _bin_len: usize,
        cfg: &InstallConfig,
        on_progress: &mut F,
    ) -> Result<(), String>
    where
        F: FnMut(f32, &str),
    {
        let contents_dir = app_bundle.join("Contents");
        let resources_dir = contents_dir.join("Resources");
        fs::create_dir_all(&resources_dir)
            .map_err(|e| format!("Failed to create bundle resources dir: {e}"))?;

        let _ = fs::write(resources_dir.join("icon.png"), ICON_PNG);

        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n\
             <dict>\n\
               <key>CFBundleName</key><string>gitfast</string>\n\
               <key>CFBundleDisplayName</key><string>gitfast</string>\n\
               <key>CFBundleIdentifier</key><string>io.github.larpingpalma.gitfast</string>\n\
               <key>CFBundleVersion</key><string>{APP_VERSION}</string>\n\
               <key>CFBundleShortVersionString</key><string>{APP_VERSION}</string>\n\
               <key>CFBundleExecutable</key><string>gitfast</string>\n\
               <key>CFBundlePackageType</key><string>APPL</string>\n\
               <key>NSHighResolutionCapable</key><true/>\n\
             </dict>\n\
             </plist>\n"
        );
        fs::write(contents_dir.join("Info.plist"), plist)
            .map_err(|e| format!("Failed to write Info.plist: {e}"))?;

        on_progress(0.86, "Linking CLI binary & uninstaller…");
        if cfg.add_to_path
            && let Some(link) = local_bin_link()
        {
            if let Some(parent) = link.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::remove_file(&link);
            let _ = symlink(target_bin, &link);
        }

        let uninstaller = contents_dir.join("MacOS").join("gitfast-uninstall");
        if let Ok(cur) = env::current_exe()
            && cur != uninstaller
            && fs::copy(&cur, &uninstaller).is_ok()
        {
            let _ = set_executable(&uninstaller);
        }

        Ok(())
    }

    pub fn platform_uninstall<F>(app_bundle: &Path, on_progress: &mut F) -> Result<(), String>
    where
        F: FnMut(f32, &str),
    {
        if let Some(link) = local_bin_link() {
            let _ = fs::remove_file(link);
        }
        on_progress(0.75, "Removing gitfast.app…");
        let _ = fs::remove_dir_all(app_bundle);
        Ok(())
    }
}

use os_impl::{platform_post_install, platform_uninstall};

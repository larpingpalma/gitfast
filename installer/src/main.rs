#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use flate2::read::ZlibDecoder;
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

const APP_NAME: &str = "gitfast";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const PUBLISHER: &str = "larpingpalma";
const UNINSTALL_REG_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\gitfast";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static PAYLOAD_ZLIB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gitfast.exe.zlib"));
static ICON_BYTES: &[u8] = include_bytes!("../../assets/icon.ico");

const MB_OK: u32 = 0x0000_0000;
const MB_YESNO: u32 = 0x0000_0004;
const MB_ICONERROR: u32 = 0x0000_0010;
const MB_ICONQUESTION: u32 = 0x0000_0020;
const MB_ICONINFORMATION: u32 = 0x0000_0040;
const IDYES: i32 = 6;
const HWND_BROADCAST: isize = 0xffff;
const WM_SETTINGCHANGE: u32 = 0x001A;
const SMTO_ABORTIFHUNG: u32 = 0x0002;

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, flags: u32) -> i32;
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

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn msg_box(title: &str, body: &str, flags: u32) -> i32 {
    let t = to_wide(title);
    let b = to_wide(body);
    unsafe { MessageBoxW(0, b.as_ptr(), t.as_ptr(), flags) }
}

fn broadcast_env_change() {
    let env_wide = to_wide("Environment");
    let mut result: usize = 0;
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            env_wide.as_ptr(),
            SMTO_ABORTIFHUNG,
            2000,
            &mut result,
        );
    }
}

fn install_dir() -> Result<PathBuf, String> {
    let local_app_data = env::var_os("LOCALAPPDATA")
        .ok_or_else(|| "LOCALAPPDATA environment variable is not set".to_string())?;
    Ok(PathBuf::from(local_app_data)
        .join("Programs")
        .join(APP_NAME))
}

fn start_menu_shortcut_path() -> Option<PathBuf> {
    let app_data = env::var_os("APPDATA")?;
    Some(
        PathBuf::from(app_data)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("gitfast.lnk"),
    )
}

fn desktop_shortcut_path() -> Option<PathBuf> {
    let profile = env::var_os("USERPROFILE")?;
    Some(PathBuf::from(profile).join("Desktop").join("gitfast.lnk"))
}

fn create_shortcut(lnk_path: &Path, target_exe: &Path, icon_path: &Path) -> Result<(), String> {
    if let Some(parent) = lnk_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create shortcut dir: {e}"))?;
    }

    let esc = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let ps_script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.WorkingDirectory = '{}'; \
         $s.IconLocation = '{}'; \
         $s.Description = 'Fast native Git desktop client'; \
         $s.Save()",
        esc(lnk_path),
        esc(target_exe),
        esc(target_exe.parent().unwrap_or(target_exe)),
        esc(icon_path),
    );

    let status = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &ps_script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("Failed to create shortcut: {e}"))?;

    if !status.success() {
        return Err(format!("Shortcut creation exited with status {status}"));
    }
    Ok(())
}

fn add_to_user_path(dir: &Path) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let env_key = hkcu
        .open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE)
        .map_err(|e| format!("Failed to open HKCU\\Environment: {e}"))?;

    let current: String = env_key.get_value("Path").unwrap_or_default();
    let dir_str = dir.to_string_lossy();
    let already_present = current
        .split(';')
        .any(|p| p.trim().eq_ignore_ascii_case(dir_str.as_ref()));

    if !already_present {
        let updated = if current.trim().is_empty() {
            dir_str.into_owned()
        } else if current.ends_with(';') {
            format!("{current}{dir_str}")
        } else {
            format!("{current};{dir_str}")
        };
        env_key
            .set_value("Path", &updated)
            .map_err(|e| format!("Failed to update user PATH: {e}"))?;
        broadcast_env_change();
    }
    Ok(())
}

fn remove_from_user_path(dir: &Path) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(env_key) = hkcu.open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE) else {
        return;
    };
    let Ok(current) = env_key.get_value::<String, _>("Path") else {
        return;
    };
    let dir_str = dir.to_string_lossy();
    let filtered: Vec<&str> = current
        .split(';')
        .filter(|p| !p.trim().is_empty() && !p.trim().eq_ignore_ascii_case(dir_str.as_ref()))
        .collect();
    let _ = env_key.set_value("Path", &filtered.join(";"));
    broadcast_env_change();
}

fn register_uninstaller(
    dir: &Path,
    exe_path: &Path,
    uninstall_exe: &Path,
    size_kb: u32,
) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(UNINSTALL_REG_KEY)
        .map_err(|e| format!("Failed to register uninstaller: {e}"))?;

    let uninstall_cmd = format!("\"{}\" --uninstall", uninstall_exe.display());
    key.set_value("DisplayName", &APP_NAME).ok();
    key.set_value("DisplayVersion", &APP_VERSION).ok();
    key.set_value("Publisher", &PUBLISHER).ok();
    key.set_value("DisplayIcon", &exe_path.display().to_string())
        .ok();
    key.set_value("InstallLocation", &dir.display().to_string())
        .ok();
    key.set_value("UninstallString", &uninstall_cmd).ok();
    key.set_value("NoModify", &1u32).ok();
    key.set_value("NoRepair", &1u32).ok();
    key.set_value("EstimatedSize", &size_kb).ok();
    Ok(())
}

fn run_install(silent: bool) -> Result<(), String> {
    let dir = install_dir()?;

    if !silent {
        let prompt = format!(
            "Install {APP_NAME} v{APP_VERSION}?\n\n\
             Location:\n{}\n\n\
             This will:\n\
             • Install gitfast.exe (no administrator rights needed)\n\
             • Add Start Menu & Desktop shortcuts\n\
             • Add gitfast to your user PATH\n\
             • Register an uninstaller in Windows Settings → Apps",
            dir.display()
        );
        if msg_box("gitfast Setup", &prompt, MB_YESNO | MB_ICONQUESTION) != IDYES {
            return Ok(());
        }
    }

    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create install folder: {e}"))?;

    // Decompress embedded gitfast.exe payload
    let mut decoder = ZlibDecoder::new(PAYLOAD_ZLIB);
    let mut exe_bytes = Vec::new();
    decoder
        .read_to_end(&mut exe_bytes)
        .map_err(|e| format!("Failed to decompress gitfast payload: {e}"))?;

    let target_exe = dir.join("gitfast.exe");
    let mut out = File::create(&target_exe).map_err(|e| {
        format!(
            "Failed to write {} (close running gitfast instances first): {e}",
            target_exe.display()
        )
    })?;
    out.write_all(&exe_bytes)
        .map_err(|e| format!("Failed to write gitfast.exe: {e}"))?;
    drop(out);

    let icon_path = dir.join("icon.ico");
    fs::write(&icon_path, ICON_BYTES).map_err(|e| format!("Failed to write icon.ico: {e}"))?;

    let uninstall_exe = dir.join("uninstall.exe");
    if let Ok(current_exe) = env::current_exe()
        && current_exe != uninstall_exe
    {
        fs::copy(&current_exe, &uninstall_exe)
            .map_err(|e| format!("Failed to copy uninstaller: {e}"))?;
    }

    if let Some(start_lnk) = start_menu_shortcut_path() {
        let _ = create_shortcut(&start_lnk, &target_exe, &icon_path);
    }
    if let Some(desk_lnk) = desktop_shortcut_path() {
        let _ = create_shortcut(&desk_lnk, &target_exe, &icon_path);
    }

    let _ = add_to_user_path(&dir);
    let size_kb = (exe_bytes.len() / 1024) as u32;
    let _ = register_uninstaller(&dir, &target_exe, &uninstall_exe, size_kb);

    if !silent {
        let done_msg =
            format!("{APP_NAME} v{APP_VERSION} was installed successfully!\n\nLaunch gitfast now?");
        if msg_box("gitfast Setup", &done_msg, MB_YESNO | MB_ICONINFORMATION) == IDYES {
            let _ = Command::new(&target_exe).spawn();
        }
    }

    Ok(())
}

fn run_uninstall(silent: bool) -> Result<(), String> {
    let dir = install_dir()?;

    if !silent {
        let prompt = format!(
            "Uninstall {APP_NAME} v{APP_VERSION} from:\n{}?",
            dir.display()
        );
        if msg_box("Uninstall gitfast", &prompt, MB_YESNO | MB_ICONQUESTION) != IDYES {
            return Ok(());
        }
    }

    if let Some(start_lnk) = start_menu_shortcut_path() {
        let _ = fs::remove_file(start_lnk);
    }
    if let Some(desk_lnk) = desktop_shortcut_path() {
        let _ = fs::remove_file(desk_lnk);
    }

    remove_from_user_path(&dir);

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let _ = hkcu.delete_subkey_all(UNINSTALL_REG_KEY);

    let _ = fs::remove_file(dir.join("gitfast.exe"));
    let _ = fs::remove_file(dir.join("icon.ico"));

    // Schedule removal of uninstall.exe and the install directory after this process exits.
    let dir_str = dir.to_string_lossy().replace('"', "");
    let cleanup_cmd = format!("ping 127.0.0.1 -n 2 >nul & rmdir /s /q \"{dir_str}\"");
    let _ = Command::new("cmd.exe")
        .args(["/C", &cleanup_cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();

    if !silent {
        msg_box(
            "Uninstall gitfast",
            "gitfast has been uninstalled.",
            MB_OK | MB_ICONINFORMATION,
        );
    }

    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let silent = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("/S") || a.eq_ignore_ascii_case("--silent"));
    let uninstall = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("--uninstall") || a.eq_ignore_ascii_case("/uninstall"));

    let result = if uninstall {
        run_uninstall(silent)
    } else {
        run_install(silent)
    };

    if let Err(err) = result {
        if !silent {
            msg_box("gitfast Setup Error", &err, MB_OK | MB_ICONERROR);
        }
        std::process::exit(1);
    }
}

#[cfg(target_os = "windows")]
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};

#[cfg(target_os = "windows")]
const APP_NAME: &str = "Screen Draw";

#[cfg(target_os = "windows")]
const EXE_NAME: &str = "screen-draw.exe";

#[cfg(target_os = "windows")]
const HOTKEY: &str = "CTRL+ALT+D";

#[cfg(target_os = "windows")]
pub fn handle_startup_install() -> io::Result<bool> {
    let args: Vec<String> = env::args().collect();

    if args.iter().any(|arg| arg == "--uninstall") {
        uninstall()?;
        return Ok(true);
    }

    if args.iter().any(|arg| arg == "--installed") || cfg!(debug_assertions) {
        return Ok(false);
    }

    let current_exe = env::current_exe()?.canonicalize()?;
    let installed_exe = installed_exe_path();

    if same_path(&current_exe, &installed_exe) {
        return Ok(false);
    }

    install_from(&current_exe, &installed_exe)?;
    Command::new(&installed_exe).arg("--installed").spawn()?;
    Ok(true)
}

#[cfg(not(target_os = "windows"))]
pub fn handle_startup_install() -> std::io::Result<bool> {
    Ok(false)
}

#[cfg(target_os = "windows")]
fn install_from(current_exe: &Path, installed_exe: &Path) -> io::Result<()> {
    if let Some(parent) = installed_exe.parent() {
        fs::create_dir_all(parent)?;
    }

    fs::copy(current_exe, installed_exe)?;
    remove_desktop_shortcut();
    remove_startup_shortcut();
    ensure_launch_hotkey(installed_exe)
}

#[cfg(target_os = "windows")]
fn uninstall() -> io::Result<()> {
    remove_start_menu_shortcut();
    remove_startup_shortcut();
    remove_desktop_shortcut();

    let install_dir = install_dir();
    if install_dir.exists() {
        fs::remove_dir_all(install_dir)?;
    }

    Ok(())
}

#[cfg(target_os = "windows")]
fn ensure_launch_hotkey(installed_exe: &Path) -> io::Result<()> {
    let shortcut_path = start_menu_shortcut_path();
    if let Some(parent) = shortcut_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let command = format!(
        "$s = New-Object -ComObject WScript.Shell; \
         $l = $s.CreateShortcut({}); \
         $l.TargetPath = {}; \
         $l.WorkingDirectory = {}; \
         $l.Description = 'Capture and draw on screenshots'; \
         $l.Hotkey = '{}'; \
         $l.Save()",
        ps_quote(&shortcut_path),
        ps_quote(installed_exe),
        ps_quote(installed_exe.parent().unwrap_or_else(|| Path::new(""))),
        HOTKEY
    );

    let status = Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &command,
        ])
        .status()?;

    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("failed to create launch hotkey"))
    }
}

#[cfg(target_os = "windows")]
fn remove_start_menu_shortcut() {
    let _ = fs::remove_file(start_menu_shortcut_path());
}

#[cfg(target_os = "windows")]
fn remove_startup_shortcut() {
    let _ = fs::remove_file(startup_shortcut_path());
}

#[cfg(target_os = "windows")]
fn remove_desktop_shortcut() {
    if let Some(user_profile) = env::var_os("USERPROFILE") {
        let _ = fs::remove_file(
            PathBuf::from(user_profile)
                .join("Desktop")
                .join("Screen Draw.lnk"),
        );
    }
}

#[cfg(target_os = "windows")]
fn installed_exe_path() -> PathBuf {
    install_dir().join(EXE_NAME)
}

#[cfg(target_os = "windows")]
fn install_dir() -> PathBuf {
    env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
        .join(APP_NAME)
}

#[cfg(target_os = "windows")]
fn start_menu_shortcut_path() -> PathBuf {
    env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Screen Draw.lnk")
}

#[cfg(target_os = "windows")]
fn startup_shortcut_path() -> PathBuf {
    env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Startup")
        .join("Screen Draw.lnk")
}

#[cfg(target_os = "windows")]
fn same_path(left: &Path, right: &Path) -> bool {
    right
        .canonicalize()
        .map(|right| {
            left.display()
                .to_string()
                .eq_ignore_ascii_case(&right.display().to_string())
        })
        .unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn ps_quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "''"))
}

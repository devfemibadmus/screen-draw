use std::{env, fs, path::PathBuf};

use crate::models::DrawingTool;

const SETTINGS_FILE: &str = "settings.txt";

pub fn load_last_tool() -> Option<DrawingTool> {
    let value = fs::read_to_string(settings_path()).ok()?;

    match value.trim() {
        "freehand" => Some(DrawingTool::Freehand),
        "rectangle" => Some(DrawingTool::Rectangle),
        "ellipse" => Some(DrawingTool::Ellipse),
        _ => None,
    }
}

pub fn save_last_tool(tool: DrawingTool) {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let value = match tool {
        DrawingTool::Freehand => "freehand",
        DrawingTool::Rectangle => "rectangle",
        DrawingTool::Ellipse => "ellipse",
    };

    let _ = fs::write(path, value);
}

fn settings_path() -> PathBuf {
    config_dir().join("screen-draw").join(SETTINGS_FILE)
}

fn config_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(path) = env::var_os("APPDATA") {
            return PathBuf::from(path);
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support");
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(path) = env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(path);
        }

        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home).join(".config");
        }
    }

    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

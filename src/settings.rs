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
    env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
        .join("screen-draw")
        .join(SETTINGS_FILE)
}

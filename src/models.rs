use eframe::egui::{Color32, Pos2};

pub struct ScreenshotImage {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy)]
pub struct ImageCrop {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

#[derive(Clone)]
pub struct DrawStyle {
    pub color: Color32,
    pub width: f32,
}

#[derive(Clone)]
pub enum DrawShape {
    Freehand {
        points: Vec<Pos2>,
        style: DrawStyle,
    },
    Rectangle {
        start: Pos2,
        end: Pos2,
        style: DrawStyle,
    },
    Ellipse {
        start: Pos2,
        end: Pos2,
        style: DrawStyle,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DrawingTool {
    Freehand,
    Rectangle,
    Ellipse,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FillMode {
    Inside,
    Outside,
}

#[derive(Clone, Copy)]
pub enum ResizeHandle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

impl ResizeHandle {
    pub const ALL: [Self; 8] = [
        Self::TopLeft,
        Self::Top,
        Self::TopRight,
        Self::Right,
        Self::BottomRight,
        Self::Bottom,
        Self::BottomLeft,
        Self::Left,
    ];
}

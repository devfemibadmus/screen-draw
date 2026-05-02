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
pub struct DrawStroke {
    pub points: Vec<Pos2>,
    pub color: Color32,
    pub width: f32,
}

use eframe::egui::{
    self, Color32, ColorImage, Context, Painter, Pos2, Rect, Sense, TextureHandle, TextureOptions,
    Vec2,
};

use crate::capture::capture_first_screen;
use crate::drawing::{draw_stroke, mark_filled_stroke, paint_stroke, screen_to_image};
use crate::image_ops::{copy_rgba_to_clipboard, crop_image_to_mask, save_png};
use crate::models::{DrawStroke, ImageCrop, ScreenshotImage};

pub struct ScreenDrawApp {
    screenshot: Option<ScreenshotImage>,
    texture: Option<TextureHandle>,
    strokes: Vec<DrawStroke>,
    active_stroke: Option<DrawStroke>,
    tool_color: Color32,
    tool_width: f32,
    status: String,
}

impl ScreenDrawApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_pixels_per_point(1.0);

        let mut app = Self {
            screenshot: None,
            texture: None,
            strokes: Vec::new(),
            active_stroke: None,
            tool_color: Color32::from_rgb(255, 64, 64),
            tool_width: 5.0,
            status: "Draw on the screenshot.".to_owned(),
        };
        app.capture(&cc.egui_ctx);
        app
    }

    fn capture(&mut self, ctx: &Context) {
        match capture_first_screen() {
            Ok(image) => {
                let color_image =
                    ColorImage::from_rgba_unmultiplied([image.width, image.height], &image.rgba);
                self.texture =
                    Some(ctx.load_texture("screenshot", color_image, TextureOptions::LINEAR));
                self.screenshot = Some(image);
                self.strokes.clear();
                self.active_stroke = None;
                self.status = "Screenshot captured. Draw on it, then save or copy.".to_owned();
            }
            Err(error) => {
                self.status = format!("Capture failed: {error}");
            }
        }
    }

    fn save(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("screen-draw.png")
            .add_filter("PNG image", &["png"])
            .save_file()
        else {
            return;
        };

        match self.export_image().and_then(|image| save_png(image, path)) {
            Ok(()) => self.status = "Saved drawn area as PNG.".to_owned(),
            Err(error) => self.status = format!("Save failed: {error}"),
        }
    }

    fn copy_to_clipboard(&mut self) {
        match self.export_image().and_then(copy_rgba_to_clipboard) {
            Ok(()) => self.status = "Copied drawn area to clipboard.".to_owned(),
            Err(error) => self.status = format!("Clipboard copy failed: {error}"),
        }
    }

    fn export_image(&self) -> Result<ScreenshotImage, String> {
        let crop = self
            .drawn_area()
            .ok_or_else(|| "draw on the screenshot first".to_owned())?;
        let mask = self.drawn_mask()?;
        self.composited_image()
            .map(|image| crop_image_to_mask(&image, crop, &mask))
    }

    fn composited_image(&self) -> Result<ScreenshotImage, String> {
        let Some(base) = &self.screenshot else {
            return Err("capture a screenshot first".to_owned());
        };

        let mut output = ScreenshotImage {
            width: base.width,
            height: base.height,
            rgba: base.rgba.clone(),
        };

        for stroke in &self.strokes {
            draw_stroke(&mut output, stroke);
        }

        if let Some(stroke) = &self.active_stroke {
            draw_stroke(&mut output, stroke);
        }

        Ok(output)
    }

    fn drawn_mask(&self) -> Result<Vec<bool>, String> {
        let Some(base) = &self.screenshot else {
            return Err("capture a screenshot first".to_owned());
        };

        let mut mask = vec![false; base.width * base.height];

        for stroke in &self.strokes {
            mark_filled_stroke(&mut mask, base.width, base.height, stroke);
        }

        if let Some(stroke) = &self.active_stroke {
            mark_filled_stroke(&mut mask, base.width, base.height, stroke);
        }

        Ok(mask)
    }

    fn drawn_area(&self) -> Option<ImageCrop> {
        let base = self.screenshot.as_ref()?;
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut padding: f32 = 0.0;

        for stroke in self.strokes.iter().chain(self.active_stroke.iter()) {
            if stroke.points.len() < 2 {
                continue;
            }

            padding = padding.max(stroke.width / 2.0 + 16.0);

            for point in &stroke.points {
                min_x = min_x.min(point.x);
                min_y = min_y.min(point.y);
                max_x = max_x.max(point.x);
                max_y = max_y.max(point.y);
            }
        }

        if !min_x.is_finite() {
            return None;
        }

        let left = (min_x - padding).floor().max(0.0) as usize;
        let top = (min_y - padding).floor().max(0.0) as usize;
        let right = (max_x + padding).ceil().min(base.width as f32) as usize;
        let bottom = (max_y + padding).ceil().min(base.height as f32) as usize;

        Some(ImageCrop {
            x: left,
            y: top,
            width: right.saturating_sub(left).max(1),
            height: bottom.saturating_sub(top).max(1),
        })
    }

    fn show_canvas(&mut self, ui: &mut egui::Ui) {
        let Some(screenshot) = &self.screenshot else {
            ui.centered_and_justified(|ui| {
                ui.label("Capture failed. Press Capture to try again.");
            });
            return;
        };

        let available = ui.available_size();
        let image_size = Vec2::new(screenshot.width as f32, screenshot.height as f32);
        let scale = (available.x / image_size.x)
            .min(available.y / image_size.y)
            .min(1.0);
        let display_size = image_size * scale;
        let (rect, response) = ui.allocate_exact_size(display_size, Sense::drag());

        if let Some(texture) = &self.texture {
            ui.painter().image(
                texture.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        self.handle_drawing(rect, scale, &response);
        self.paint_strokes(ui.painter(), rect, scale);
    }

    fn handle_drawing(&mut self, rect: Rect, scale: f32, response: &egui::Response) {
        if response.drag_started() {
            if let Some(pos) = response.interact_pointer_pos() {
                self.active_stroke = Some(DrawStroke {
                    points: vec![screen_to_image(pos, rect, scale)],
                    color: self.tool_color,
                    width: self.tool_width,
                });
            }
        }

        if response.dragged() {
            if let (Some(pos), Some(stroke)) =
                (response.interact_pointer_pos(), self.active_stroke.as_mut())
            {
                let image_pos = screen_to_image(pos, rect, scale);
                if stroke
                    .points
                    .last()
                    .map_or(true, |last| last.distance(image_pos) >= 1.0)
                {
                    stroke.points.push(image_pos);
                }
            }
        }

        if response.drag_stopped() {
            if let Some(stroke) = self.active_stroke.take() {
                if stroke.points.len() > 1 {
                    self.strokes.push(stroke);
                }
            }
        }
    }

    fn paint_strokes(&self, painter: &Painter, rect: Rect, scale: f32) {
        for stroke in &self.strokes {
            paint_stroke(painter, rect, scale, stroke);
        }

        if let Some(stroke) = &self.active_stroke {
            paint_stroke(painter, rect, scale, stroke);
        }
    }
}

impl eframe::App for ScreenDrawApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Capture").clicked() {
                    self.capture(ctx);
                }

                if ui.button("Undo").clicked() {
                    self.strokes.pop();
                }

                if ui.button("Clear").clicked() {
                    self.strokes.clear();
                    self.active_stroke = None;
                }

                if ui.button("Save PNG").clicked() {
                    self.save();
                }

                if ui.button("Copy").clicked() {
                    self.copy_to_clipboard();
                }

                if ui.button("Exit").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }

                ui.separator();
                ui.label("Color");
                ui.color_edit_button_srgba(&mut self.tool_color);
                ui.label("Width");
                ui.add(egui::Slider::new(&mut self.tool_width, 1.0..=30.0).show_value(false));
                ui.separator();
                ui.label(&self.status);
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            self.show_canvas(ui);
        });
    }
}

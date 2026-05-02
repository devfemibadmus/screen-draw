use eframe::egui::{
    self, Align2, Color32, ColorImage, Context, CornerRadius, Frame, Margin, Painter, Pos2, Rect,
    RichText, Sense, Stroke, TextureHandle, TextureOptions, Vec2,
};

use crate::capture::capture_first_screen;
use crate::drawing::{
    draw_shape, hit_test_shape, mark_filled_shape, paint_shape, screen_to_image, shape_bounds,
    translate_shape,
};
use crate::image_ops::{copy_rgba_to_clipboard, crop_image_to_mask};
use crate::models::{DrawShape, DrawStyle, DrawingTool, ImageCrop, ScreenshotImage};

pub struct ScreenDrawApp {
    screenshot: Option<ScreenshotImage>,
    texture: Option<TextureHandle>,
    shapes: Vec<DrawShape>,
    active_shape: Option<DrawShape>,
    drag_mode: DragMode,
    current_tool: DrawingTool,
    tool_color: Color32,
    tool_width: f32,
    status: String,
}

enum DragMode {
    None,
    Drawing,
    Moving { index: usize, last_pos: Pos2 },
}

impl ScreenDrawApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_pixels_per_point(1.0);
        cc.egui_ctx.set_visuals(egui::Visuals::light());

        let mut app = Self {
            screenshot: None,
            texture: None,
            shapes: Vec::new(),
            active_shape: None,
            drag_mode: DragMode::None,
            current_tool: DrawingTool::Freehand,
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
                self.shapes.clear();
                self.active_shape = None;
                self.drag_mode = DragMode::None;
                self.status = "Screenshot captured. Draw, then press Ctrl+C.".to_owned();
            }
            Err(error) => {
                self.status = format!("Capture failed: {error}");
            }
        }
    }

    fn copy_to_clipboard_and_close(&mut self, ctx: &Context) {
        match self.export_image().and_then(copy_rgba_to_clipboard) {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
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

        for shape in &self.shapes {
            draw_shape(&mut output, shape);
        }

        if let Some(shape) = &self.active_shape {
            draw_shape(&mut output, shape);
        }

        Ok(output)
    }

    fn drawn_mask(&self) -> Result<Vec<bool>, String> {
        let Some(base) = &self.screenshot else {
            return Err("capture a screenshot first".to_owned());
        };

        let mut mask = vec![false; base.width * base.height];

        for shape in &self.shapes {
            mark_filled_shape(&mut mask, base.width, base.height, shape);
        }

        if let Some(shape) = &self.active_shape {
            mark_filled_shape(&mut mask, base.width, base.height, shape);
        }

        Ok(mask)
    }

    fn drawn_area(&self) -> Option<ImageCrop> {
        let base = self.screenshot.as_ref()?;
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;

        for shape in self.shapes.iter().chain(self.active_shape.iter()) {
            let bounds = shape_bounds(shape)?;
            min_x = min_x.min(bounds.left());
            min_y = min_y.min(bounds.top());
            max_x = max_x.max(bounds.right());
            max_y = max_y.max(bounds.bottom());
        }

        if !min_x.is_finite() {
            return None;
        }

        let left = min_x.floor().max(0.0) as usize;
        let top = min_y.floor().max(0.0) as usize;
        let right = max_x.ceil().min(base.width as f32) as usize;
        let bottom = max_y.ceil().min(base.height as f32) as usize;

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

        let preview_image = self.preview_image(screenshot);
        if let Some(texture) = self.texture.as_mut() {
            texture.set(preview_image, TextureOptions::LINEAR);
        }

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
        self.paint_shapes(ui.painter(), rect, scale);
    }

    fn preview_image(&self, screenshot: &ScreenshotImage) -> ColorImage {
        let mut rgba = screenshot.rgba.clone();
        let mask = self
            .drawn_mask()
            .unwrap_or_else(|_| vec![false; screenshot.width * screenshot.height]);
        let has_selection = mask.iter().any(|selected| *selected);

        for pixel_index in 0..(screenshot.width * screenshot.height) {
            if has_selection && mask[pixel_index] {
                continue;
            }

            let channel_index = pixel_index * 4;
            rgba[channel_index] = ((rgba[channel_index] as f32) * 0.36) as u8;
            rgba[channel_index + 1] = ((rgba[channel_index + 1] as f32) * 0.36) as u8;
            rgba[channel_index + 2] = ((rgba[channel_index + 2] as f32) * 0.36) as u8;
        }

        ColorImage::from_rgba_unmultiplied([screenshot.width, screenshot.height], &rgba)
    }

    fn handle_drawing(&mut self, rect: Rect, scale: f32, response: &egui::Response) {
        if response.drag_started() {
            if let Some(pos) = response.interact_pointer_pos() {
                let image_pos = screen_to_image(pos, rect, scale);
                if let Some(index) = self.hit_shape(image_pos) {
                    self.drag_mode = DragMode::Moving {
                        index,
                        last_pos: image_pos,
                    };
                } else {
                    self.active_shape = Some(self.new_shape(image_pos));
                    self.drag_mode = DragMode::Drawing;
                }
            }
        }

        if response.dragged() {
            if let Some(pos) = response.interact_pointer_pos() {
                let image_pos = screen_to_image(pos, rect, scale);
                match &mut self.drag_mode {
                    DragMode::Drawing => self.update_active_shape(image_pos),
                    DragMode::Moving { index, last_pos } => {
                        if let Some(shape) = self.shapes.get_mut(*index) {
                            translate_shape(shape, image_pos - *last_pos);
                            *last_pos = image_pos;
                        }
                    }
                    DragMode::None => {}
                }
            }
        }

        if response.drag_stopped() {
            if matches!(self.drag_mode, DragMode::Drawing) {
                if let Some(shape) = self.active_shape.take() {
                    if shape_is_valid(&shape) {
                        self.shapes.push(shape);
                    }
                }
            }
            self.drag_mode = DragMode::None;
        }
    }

    fn paint_shapes(&self, painter: &Painter, rect: Rect, scale: f32) {
        for shape in &self.shapes {
            paint_shape(painter, rect, scale, shape);
        }

        if let Some(shape) = &self.active_shape {
            paint_shape(painter, rect, scale, shape);
        }
    }

    fn new_shape(&self, start: Pos2) -> DrawShape {
        let style = DrawStyle {
            color: self.tool_color,
            width: self.tool_width,
        };

        match self.current_tool {
            DrawingTool::Freehand => DrawShape::Freehand {
                points: vec![start],
                style,
            },
            DrawingTool::Rectangle => DrawShape::Rectangle {
                start,
                end: start,
                style,
            },
            DrawingTool::Ellipse => DrawShape::Ellipse {
                start,
                end: start,
                style,
            },
        }
    }

    fn update_active_shape(&mut self, point: Pos2) {
        match self.active_shape.as_mut() {
            Some(DrawShape::Freehand { points, .. }) => {
                if points
                    .last()
                    .map_or(true, |last| last.distance(point) >= 1.0)
                {
                    points.push(point);
                }
            }
            Some(DrawShape::Rectangle { start, end, .. })
            | Some(DrawShape::Ellipse { start, end, .. }) => {
                *end = constrained_square_end(*start, point);
            }
            None => {}
        }
    }

    fn hit_shape(&self, point: Pos2) -> Option<usize> {
        self.shapes
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, shape)| hit_test_shape(shape, point).then_some(index))
    }
}

impl eframe::App for ScreenDrawApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        if ctx.input_mut(copy_shortcut_pressed) {
            self.copy_to_clipboard_and_close(ctx);
        }

        egui::CentralPanel::default()
            .frame(Frame::default().fill(Color32::BLACK))
            .show(ctx, |ui| {
                self.show_canvas(ui);
            });

        self.show_floating_toolbar(ctx);
    }
}

impl ScreenDrawApp {
    fn show_floating_toolbar(&mut self, ctx: &Context) {
        egui::Area::new(egui::Id::new("floating_toolbar"))
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 18.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::default()
                    .fill(Color32::from_rgb(28, 28, 28))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(92, 92, 92)))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(7, 6))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                        ui.horizontal(|ui| {
                            if toolbar_button(
                                ui,
                                "Free hand",
                                self.current_tool == DrawingTool::Freehand,
                            )
                            .clicked()
                            {
                                self.current_tool = DrawingTool::Freehand;
                            }

                            if toolbar_button(
                                ui,
                                "Square",
                                self.current_tool == DrawingTool::Rectangle,
                            )
                            .clicked()
                            {
                                self.current_tool = DrawingTool::Rectangle;
                            }

                            if toolbar_button(
                                ui,
                                "Circle",
                                self.current_tool == DrawingTool::Ellipse,
                            )
                            .clicked()
                            {
                                self.current_tool = DrawingTool::Ellipse;
                            }

                            ui.separator();

                            if toolbar_button(ui, "Undo", false).clicked() {
                                self.shapes.clear();
                                self.active_shape = None;
                                self.drag_mode = DragMode::None;
                            }

                            if toolbar_button(ui, "X", false).clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });

                        if self.status.starts_with("Clipboard copy failed")
                            || self.status.starts_with("Capture failed")
                        {
                            ui.label(RichText::new(&self.status).color(Color32::LIGHT_RED));
                        }
                    });
            });
    }
}

fn toolbar_button(ui: &mut egui::Ui, text: &str, selected: bool) -> egui::Response {
    let fill = if selected {
        Color32::from_rgb(23, 92, 211)
    } else {
        Color32::from_rgb(37, 37, 37)
    };

    let stroke = if selected {
        Stroke::new(1.5, Color32::from_rgb(126, 183, 255))
    } else {
        Stroke::new(1.0, Color32::from_rgb(78, 78, 78))
    };

    ui.add(
        egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(5))
            .min_size(Vec2::new(48.0, 32.0)),
    )
}

fn shape_is_valid(shape: &DrawShape) -> bool {
    match shape {
        DrawShape::Freehand { points, .. } => points.len() > 1,
        DrawShape::Rectangle { start, end, .. } | DrawShape::Ellipse { start, end, .. } => {
            start.distance(*end) >= 4.0
        }
    }
}

fn constrained_square_end(start: Pos2, current: Pos2) -> Pos2 {
    let delta = current - start;
    let side = delta.x.abs().max(delta.y.abs());
    let sign_x = if delta.x < 0.0 {
        -1.0
    } else if delta.x > 0.0 {
        1.0
    } else {
        0.0
    };
    let sign_y = if delta.y < 0.0 {
        -1.0
    } else if delta.y > 0.0 {
        1.0
    } else {
        0.0
    };
    Pos2::new(start.x + side * sign_x, start.y + side * sign_y)
}

fn copy_shortcut_pressed(input: &mut egui::InputState) -> bool {
    if input.consume_key(egui::Modifiers::CTRL, egui::Key::C)
        || input.consume_key(egui::Modifiers::COMMAND, egui::Key::C)
    {
        return true;
    }

    let pressed = input.events.iter().any(|event| match event {
        egui::Event::Copy => true,
        egui::Event::Key {
            key,
            pressed,
            modifiers,
            ..
        } => *pressed && *key == egui::Key::C && (modifiers.ctrl || modifiers.command),
        _ => false,
    });

    if pressed {
        input.events.retain(|event| {
            !matches!(event, egui::Event::Copy)
                && !matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::C,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.ctrl || modifiers.command
                )
        });
    }

    pressed
}

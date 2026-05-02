use eframe::egui::{
    self, Align2, Color32, ColorImage, Context, CornerRadius, Frame, Margin, Painter, Pos2, Rect,
    RichText, Sense, Stroke, TextureHandle, TextureOptions, Vec2,
};

use crate::capture::capture_first_screen;
use crate::drawing::{
    handle_position, hit_test_shape, mark_filled_shape, paint_shape, resize_handle_at,
    resize_shape, screen_to_image, shape_bounds, translate_shape,
};
use crate::image_ops::{copy_rgba_to_clipboard, crop_image_to_mask};
use crate::models::{DrawShape, DrawStyle, DrawingTool, ImageCrop, ResizeHandle, ScreenshotImage};

pub struct ScreenDrawApp {
    screenshot: Option<ScreenshotImage>,
    texture: Option<TextureHandle>,
    shapes: Vec<DrawShape>,
    active_shape: Option<DrawShape>,
    drag_mode: DragMode,
    selected_shape: Option<usize>,
    current_tool: DrawingTool,
    tool_color: Color32,
    tool_width: f32,
    status: String,
}

enum DragMode {
    None,
    Drawing,
    Moving { index: usize, last_pos: Pos2 },
    Resizing { index: usize, handle: ResizeHandle },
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
            selected_shape: None,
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
                self.selected_shape = None;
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
        let mask = self.drawn_mask()?;
        let crop = mask_bounds(&mask, self.screenshot.as_ref().unwrap().width)
            .ok_or_else(|| "draw on the screenshot first".to_owned())?;
        let Some(base) = &self.screenshot else {
            return Err("capture a screenshot first".to_owned());
        };

        Ok(crop_image_to_mask(base, crop, &mask))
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
        self.paint_resize_handles(ui.painter(), rect, scale);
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
                if let Some((index, handle)) = self.hit_resize_handle(image_pos, scale) {
                    self.selected_shape = Some(index);
                    self.drag_mode = DragMode::Resizing { index, handle };
                } else if let Some(index) = self.hit_shape(image_pos) {
                    self.selected_shape = Some(index);
                    self.drag_mode = DragMode::Moving {
                        index,
                        last_pos: image_pos,
                    };
                } else {
                    self.selected_shape = None;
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
                    DragMode::Resizing { index, handle } => {
                        if let Some(shape) = self.shapes.get_mut(*index) {
                            resize_shape(shape, *handle, image_pos);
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
                        self.selected_shape = Some(self.shapes.len() - 1);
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

    fn paint_resize_handles(&self, painter: &Painter, rect: Rect, scale: f32) {
        let Some(index) = self.selected_shape else {
            return;
        };
        let Some(shape) = self.shapes.get(index) else {
            return;
        };
        let Some(bounds) = shape_bounds(shape) else {
            return;
        };

        let screen_bounds = Rect::from_min_max(
            image_to_screen(bounds.left_top(), rect, scale),
            image_to_screen(bounds.right_bottom(), rect, scale),
        );
        painter.rect_stroke(
            screen_bounds,
            0.0,
            Stroke::new(1.0, Color32::from_rgb(120, 170, 255)),
            egui::StrokeKind::Middle,
        );

        for handle in ResizeHandle::ALL {
            let pos = image_to_screen(handle_position(bounds, handle), rect, scale);
            let handle_rect = Rect::from_center_size(pos, Vec2::splat(9.0));
            painter.rect_filled(handle_rect, 2.0, Color32::WHITE);
            painter.rect_stroke(
                handle_rect,
                2.0,
                Stroke::new(1.0, Color32::from_rgb(35, 105, 225)),
                egui::StrokeKind::Middle,
            );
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

    fn hit_resize_handle(&self, point: Pos2, scale: f32) -> Option<(usize, ResizeHandle)> {
        let tolerance = 8.0 / scale.max(0.1);
        self.shapes
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, shape)| {
                resize_handle_at(shape, point, tolerance).map(|handle| (index, handle))
            })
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
                    .fill(Color32::from_rgb(26, 26, 24))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(76, 74, 68)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(9, 7))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(10.0, 0.0);
                        ui.horizontal(|ui| {
                            if icon_button(
                                ui,
                                ToolbarIcon::Freehand,
                                "Free hand",
                                self.current_tool == DrawingTool::Freehand,
                            )
                            .clicked()
                            {
                                self.current_tool = DrawingTool::Freehand;
                            }

                            if icon_button(
                                ui,
                                ToolbarIcon::Square,
                                "Square",
                                self.current_tool == DrawingTool::Rectangle,
                            )
                            .clicked()
                            {
                                self.current_tool = DrawingTool::Rectangle;
                            }

                            if icon_button(
                                ui,
                                ToolbarIcon::Circle,
                                "Circle",
                                self.current_tool == DrawingTool::Ellipse,
                            )
                            .clicked()
                            {
                                self.current_tool = DrawingTool::Ellipse;
                            }

                            ui.add_space(8.0);
                            vertical_divider(ui);
                            ui.add_space(8.0);

                            if icon_button(ui, ToolbarIcon::Undo, "Undo", false).clicked() {
                                self.shapes.clear();
                                self.active_shape = None;
                                self.drag_mode = DragMode::None;
                                self.selected_shape = None;
                            }

                            if icon_button(ui, ToolbarIcon::Close, "Close", false).clicked() {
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

#[derive(Clone, Copy)]
enum ToolbarIcon {
    Freehand,
    Square,
    Circle,
    Undo,
    Close,
}

fn icon_button(
    ui: &mut egui::Ui,
    icon: ToolbarIcon,
    tooltip: &str,
    selected: bool,
) -> egui::Response {
    let fill = if selected {
        Color32::from_rgb(196, 116, 42)
    } else {
        Color32::from_rgb(38, 38, 35)
    };

    let stroke = if selected {
        Stroke::new(1.5, Color32::from_rgb(255, 184, 94))
    } else {
        Stroke::new(1.0, Color32::from_rgb(82, 80, 73))
    };

    let (rect, response) = ui.allocate_exact_size(Vec2::new(40.0, 36.0), Sense::click());
    let fill = if response.hovered() && !selected {
        Color32::from_rgb(50, 49, 44)
    } else {
        fill
    };

    ui.painter().rect_filled(rect, 7.0, fill);
    ui.painter()
        .rect_stroke(rect, 7.0, stroke, egui::StrokeKind::Middle);
    paint_toolbar_icon(ui.painter(), rect, icon);

    response.on_hover_text(tooltip)
}

fn paint_toolbar_icon(painter: &Painter, rect: Rect, icon: ToolbarIcon) {
    let color = Color32::WHITE;
    let stroke = Stroke::new(1.8, color);
    let center = rect.center();

    match icon {
        ToolbarIcon::Freehand => {
            let points = vec![
                Pos2::new(rect.left() + 10.0, center.y + 5.0),
                Pos2::new(rect.left() + 15.0, center.y - 3.0),
                Pos2::new(rect.left() + 20.0, center.y + 2.0),
                Pos2::new(rect.left() + 25.0, center.y - 5.0),
                Pos2::new(rect.left() + 30.0, center.y + 3.0),
            ];
            painter.add(egui::Shape::line(points, stroke));
        }
        ToolbarIcon::Square => {
            let icon_rect = Rect::from_center_size(center, Vec2::new(17.0, 17.0));
            painter.rect_stroke(icon_rect, 1.5, stroke, egui::StrokeKind::Middle);
        }
        ToolbarIcon::Circle => {
            painter.circle_stroke(center, 9.0, stroke);
        }
        ToolbarIcon::Undo => {
            let arc = vec![
                Pos2::new(center.x + 8.0, center.y - 5.0),
                Pos2::new(center.x + 2.0, center.y - 9.0),
                Pos2::new(center.x - 6.0, center.y - 7.0),
                Pos2::new(center.x - 10.0, center.y),
                Pos2::new(center.x - 5.0, center.y + 7.0),
                Pos2::new(center.x + 5.0, center.y + 6.0),
            ];
            painter.add(egui::Shape::line(arc, stroke));
            painter.line_segment(
                [
                    Pos2::new(center.x - 6.0, center.y - 7.0),
                    Pos2::new(center.x - 5.0, center.y - 14.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - 6.0, center.y - 7.0),
                    Pos2::new(center.x - 13.0, center.y - 7.0),
                ],
                stroke,
            );
        }
        ToolbarIcon::Close => {
            painter.line_segment(
                [
                    Pos2::new(center.x - 7.0, center.y - 7.0),
                    Pos2::new(center.x + 7.0, center.y + 7.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + 7.0, center.y - 7.0),
                    Pos2::new(center.x - 7.0, center.y + 7.0),
                ],
                stroke,
            );
        }
    }
}

fn vertical_divider(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 28.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, 0.5, Color32::from_rgb(70, 68, 62));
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

fn image_to_screen(pos: Pos2, rect: Rect, scale: f32) -> Pos2 {
    Pos2::new(rect.min.x + pos.x * scale, rect.min.y + pos.y * scale)
}

fn mask_bounds(mask: &[bool], image_width: usize) -> Option<ImageCrop> {
    let image_height = mask.len().checked_div(image_width)?;
    let mut min_x = image_width;
    let mut min_y = image_height;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut found = false;

    for (index, selected) in mask.iter().enumerate() {
        if !selected {
            continue;
        }

        let x = index % image_width;
        let y = index / image_width;
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
        found = true;
    }

    found.then_some(ImageCrop {
        x: min_x,
        y: min_y,
        width: max_x - min_x + 1,
        height: max_y - min_y + 1,
    })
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

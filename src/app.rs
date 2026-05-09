use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
};

use eframe::egui::{
    self, Align2, Color32, ColorImage, Context, CornerRadius, CursorIcon, Frame, Margin, Painter,
    Pos2, Rect, Sense, Stroke, TextureHandle, TextureOptions, Vec2,
};

use crate::capture::capture_first_screen;
use crate::drawing::{
    handle_position, hit_test_shape, mark_filled_shape, mark_joined_freehand_selection,
    paint_shape, resize_handle_at, resize_shape, screen_to_image, shape_bounds, translate_shape,
};
use crate::hotkeys::{HotkeyEvent, start_hotkey_listener};
use crate::image_ops::{copy_rgba_to_clipboard, crop_image_to_mask};
use crate::input::shortcuts::{copy_shortcut_pressed, paste_shortcut_pressed};
use crate::models::{DrawShape, DrawStyle, DrawingTool, FillMode, ResizeHandle, ScreenshotImage};
use crate::recorder::{RecordingRequest, default_recording_path, record_gif};
use crate::selection::crop::mask_bounds;
use crate::settings::{load_last_tool, save_last_tool};
use crate::ui::toolbar::{
    ToolbarAction, action_button, active_tool_button, fill_mode_button, tool_dropdown_button,
    vertical_divider,
};

const TOOLBAR_SIDE_MARGIN: f32 = 9.0;
const TOOLBAR_SHAPE_BRANCH_WIDTH: f32 = 58.0;

pub struct ScreenDrawApp {
    screenshot: Option<ScreenshotImage>,
    texture: Option<TextureHandle>,
    preview_dirty: bool,
    shapes: Vec<DrawShape>,
    active_shape: Option<DrawShape>,
    drag_mode: DragMode,
    selected_shape: Option<usize>,
    copied_shape: Option<DrawShape>,
    current_tool: DrawingTool,
    shape_menu_open: bool,
    shape_menu_anchor: Option<Rect>,
    shape_menu_rect: Option<Rect>,
    close_menu_open: bool,
    close_menu_anchor: Option<Rect>,
    close_menu_rect: Option<Rect>,
    pass_through: bool,
    hotkey_events: Receiver<HotkeyEvent>,
    recording: bool,
    recording_stop: Option<Arc<AtomicBool>>,
    recording_result: Option<Receiver<Result<PathBuf, String>>>,
    fill_mode: FillMode,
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
        let current_tool = load_last_tool().unwrap_or(DrawingTool::Freehand);
        let (hotkey_sender, hotkey_events) = mpsc::channel();
        start_hotkey_listener(hotkey_sender);

        let mut app = Self {
            screenshot: None,
            texture: None,
            preview_dirty: false,
            shapes: Vec::new(),
            active_shape: None,
            drag_mode: DragMode::None,
            selected_shape: None,
            copied_shape: None,
            current_tool,
            shape_menu_open: false,
            shape_menu_anchor: None,
            shape_menu_rect: None,
            close_menu_open: false,
            close_menu_anchor: None,
            close_menu_rect: None,
            pass_through: false,
            hotkey_events,
            recording: false,
            recording_stop: None,
            recording_result: None,
            fill_mode: FillMode::Inside,
            tool_color: Color32::from_rgb(255, 64, 64),
            tool_width: 1.5,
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
                self.preview_dirty = false;
                self.shapes.clear();
                self.active_shape = None;
                self.drag_mode = DragMode::None;
                self.selected_shape = None;
                self.copied_shape = None;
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
        let inside_mask = self.drawn_mask()?;
        let Some(base) = &self.screenshot else {
            return Err("capture a screenshot first".to_owned());
        };
        if !inside_mask.iter().any(|selected| *selected) {
            return Ok(ScreenshotImage {
                width: base.width,
                height: base.height,
                rgba: base.rgba.clone(),
            });
        }

        let mask = self.output_mask(&inside_mask);
        let crop = self
            .output_crop(&inside_mask, &mask, base.width, base.height)
            .ok_or_else(|| "draw on the screenshot first".to_owned())?;

        Ok(crop_image_to_mask(base, crop, &mask))
    }

    fn output_mask(&self, inside_mask: &[bool]) -> Vec<bool> {
        match self.fill_mode {
            FillMode::Inside => inside_mask.to_vec(),
            FillMode::Outside => inside_mask.iter().map(|selected| !selected).collect(),
        }
    }

    fn output_crop(
        &self,
        inside_mask: &[bool],
        output_mask: &[bool],
        image_width: usize,
        image_height: usize,
    ) -> Option<crate::models::ImageCrop> {
        match self.fill_mode {
            FillMode::Inside => mask_bounds(output_mask, image_width),
            FillMode::Outside => {
                mask_bounds(inside_mask, image_width).map(|_| crate::models::ImageCrop {
                    x: 0,
                    y: 0,
                    width: image_width,
                    height: image_height,
                })
            }
        }
    }

    fn drawn_mask(&self) -> Result<Vec<bool>, String> {
        let Some(base) = &self.screenshot else {
            return Err("capture a screenshot first".to_owned());
        };

        let mut mask = vec![false; base.width * base.height];

        mark_joined_freehand_selection(
            &mut mask,
            base.width,
            base.height,
            self.shapes
                .iter()
                .chain(self.active_shape.iter())
                .filter(|shape| matches!(shape, DrawShape::Freehand { .. }))
                .cloned(),
        );

        for shape in self
            .shapes
            .iter()
            .chain(self.active_shape.iter())
            .filter(|shape| !matches!(shape, DrawShape::Freehand { .. }))
        {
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

        let available = ui.available_size();
        let image_size = Vec2::new(screenshot.width as f32, screenshot.height as f32);
        let scale = (available.x / image_size.x)
            .min(available.y / image_size.y)
            .min(1.0);
        let display_size = image_size * scale;
        let (rect, response) = ui.allocate_exact_size(display_size, Sense::drag());

        if !self.pass_through
            && let Some(texture) = &self.texture
        {
            ui.painter().image(
                texture.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        if !self.pass_through {
            self.handle_drawing(rect, scale, &response);
            self.update_preview_texture_if_needed();
            self.update_canvas_cursor(ui.ctx(), rect, scale, &response);
        }
        self.paint_shapes(ui.painter(), rect, scale);
        if !self.pass_through {
            self.paint_resize_handles(ui.painter(), rect, scale);
            self.show_selected_shape_actions(ui.ctx(), rect, scale);
        }
    }

    fn preview_image(&self, screenshot: &ScreenshotImage) -> ColorImage {
        let mut rgba = screenshot.rgba.clone();
        let inside_mask = self
            .drawn_mask()
            .unwrap_or_else(|_| vec![false; screenshot.width * screenshot.height]);
        let has_selection = inside_mask.iter().any(|selected| *selected);
        let mask = self.output_mask(&inside_mask);

        for pixel_index in 0..(screenshot.width * screenshot.height) {
            if has_selection && mask[pixel_index] {
                continue;
            }

            let channel_index = pixel_index * 4;
            rgba[channel_index] = ((rgba[channel_index] as f32) * 0.84) as u8;
            rgba[channel_index + 1] = ((rgba[channel_index + 1] as f32) * 0.84) as u8;
            rgba[channel_index + 2] = ((rgba[channel_index + 2] as f32) * 0.84) as u8;
        }

        ColorImage::from_rgba_unmultiplied([screenshot.width, screenshot.height], &rgba)
    }

    fn handle_drawing(&mut self, rect: Rect, scale: f32, response: &egui::Response) {
        let mut should_unlock_screen = false;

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
                            self.preview_dirty = true;
                        }
                    }
                    DragMode::Resizing { index, handle } => {
                        if let Some(shape) = self.shapes.get_mut(*index) {
                            resize_shape(shape, *handle, image_pos);
                            self.preview_dirty = true;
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
                        self.preview_dirty = true;
                        should_unlock_screen = true;
                    }
                }
            }
            self.drag_mode = DragMode::None;
        }

        if should_unlock_screen {
            self.set_screen_unlocked(&response.ctx, true);
        }
    }

    fn update_preview_texture_if_needed(&mut self) {
        if !self.preview_dirty || !matches!(self.drag_mode, DragMode::None) {
            return;
        }

        let Some(screenshot) = &self.screenshot else {
            return;
        };
        let preview_image = self.preview_image(screenshot);
        if let Some(texture) = self.texture.as_mut() {
            texture.set(preview_image, TextureOptions::LINEAR);
        }
        self.preview_dirty = false;
    }

    fn update_canvas_cursor(
        &self,
        ctx: &Context,
        rect: Rect,
        scale: f32,
        response: &egui::Response,
    ) {
        let active_cursor = match self.drag_mode {
            DragMode::Moving { .. } => Some(CursorIcon::Grabbing),
            DragMode::Resizing { handle, .. } => Some(resize_cursor(handle)),
            DragMode::Drawing | DragMode::None => None,
        };

        if let Some(cursor) = active_cursor {
            ctx.set_cursor_icon(cursor);
            return;
        }

        if !response.hovered() {
            return;
        }

        let Some(pos) = response.hover_pos() else {
            return;
        };
        let image_pos = screen_to_image(pos, rect, scale);

        if let Some((_, handle)) = self.hit_resize_handle(image_pos, scale) {
            ctx.set_cursor_icon(resize_cursor(handle));
        } else if self.hit_shape(image_pos).is_some() {
            ctx.set_cursor_icon(CursorIcon::Grab);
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

    fn show_selected_shape_actions(&mut self, ctx: &Context, canvas_rect: Rect, scale: f32) {
        if !matches!(self.drag_mode, DragMode::None) {
            return;
        }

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
            image_to_screen(bounds.left_top(), canvas_rect, scale),
            image_to_screen(bounds.right_bottom(), canvas_rect, scale),
        );
        let viewport = ctx.input(|input| input.content_rect());
        let size = Vec2::new(134.0, 42.0);
        let above = screen_bounds.top() - size.y - 10.0;
        let y = if above >= 10.0 {
            above
        } else {
            (screen_bounds.bottom() + 10.0).min(viewport.bottom() - size.y - 10.0)
        };
        let x = (screen_bounds.center().x - size.x / 2.0)
            .clamp(viewport.left() + 10.0, viewport.right() - size.x - 10.0);

        let mut copy_clicked = false;
        let mut paste_clicked = false;
        let mut remove_clicked = false;

        egui::Area::new(egui::Id::new("selected_shape_actions"))
            .fixed_pos(Pos2::new(x, y))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::default()
                    .fill(Color32::from_rgb(26, 26, 24))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(76, 74, 68)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                        ui.horizontal(|ui| {
                            if mini_action_button(ui, MiniActionIcon::Copy, "Copy").clicked() {
                                copy_clicked = true;
                            }

                            if self.copied_shape.is_some()
                                && mini_action_button(ui, MiniActionIcon::Paste, "Paste").clicked()
                            {
                                paste_clicked = true;
                            }

                            if mini_action_button(ui, MiniActionIcon::Remove, "Remove").clicked() {
                                remove_clicked = true;
                            }
                        });
                    });
            });

        if copy_clicked {
            match self.copy_selected_shape(index) {
                Ok(()) => {
                    self.copied_shape = self.shapes.get(index).cloned();
                    self.status = "Copied selected area.".to_owned();
                }
                Err(error) => self.status = format!("Clipboard copy failed: {error}"),
            }
        }

        if paste_clicked {
            self.paste_copied_shape();
        }

        if remove_clicked && index < self.shapes.len() {
            self.shapes.remove(index);
            self.selected_shape = None;
            self.drag_mode = DragMode::None;
            self.preview_dirty = true;
        }
    }

    fn copy_selected_shape(&self, index: usize) -> Result<(), String> {
        let Some(base) = &self.screenshot else {
            return Err("capture a screenshot first".to_owned());
        };
        let Some(shape) = self.shapes.get(index) else {
            return Err("selected shape not found".to_owned());
        };

        let mut mask = vec![false; base.width * base.height];
        mark_filled_shape(&mut mask, base.width, base.height, shape);
        let inside_mask = mask;
        let mask = self.output_mask(&inside_mask);
        let crop = self
            .output_crop(&inside_mask, &mask, base.width, base.height)
            .ok_or_else(|| "selected shape has no captured area".to_owned())?;
        copy_rgba_to_clipboard(crop_image_to_mask(base, crop, &mask))
    }

    fn paste_copied_shape(&mut self) {
        let Some(mut shape) = self.copied_shape.clone() else {
            self.status = "No copied shape to paste.".to_owned();
            return;
        };

        translate_shape(&mut shape, Vec2::new(18.0, 18.0));
        self.shapes.push(shape.clone());
        self.copied_shape = Some(shape);
        self.selected_shape = Some(self.shapes.len() - 1);
        self.drag_mode = DragMode::None;
        self.preview_dirty = true;
        self.status = "Pasted copied shape.".to_owned();
    }

    fn select_tool(&mut self, tool: DrawingTool) {
        self.current_tool = tool;
        save_last_tool(tool);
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
                    .map_or(true, |last| last.distance(point) >= 0.35)
                {
                    points.push(point);
                }
            }
            Some(DrawShape::Rectangle { end, .. }) | Some(DrawShape::Ellipse { end, .. }) => {
                *end = point;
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
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.poll_hotkeys(ctx);
        self.poll_recording();

        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        if ctx.input(|input| {
            input.key_pressed(egui::Key::F8)
                || (input.key_pressed(egui::Key::D)
                    && input.modifiers.ctrl
                    && input.modifiers.shift)
        }) {
            self.set_screen_unlocked(ctx, !self.pass_through);
        }

        if ctx.input_mut(copy_shortcut_pressed) {
            self.copy_to_clipboard_and_close(ctx);
        }

        if ctx.input_mut(paste_shortcut_pressed) {
            self.paste_copied_shape();
        }

        egui::CentralPanel::default()
            .frame(Frame::default().fill(if self.pass_through {
                Color32::TRANSPARENT
            } else {
                Color32::BLACK
            }))
            .show(ctx, |ui| {
                self.show_canvas(ui);
            });

        self.show_floating_toolbar(ctx);
    }
}

impl ScreenDrawApp {
    fn poll_hotkeys(&mut self, ctx: &Context) {
        while let Ok(event) = self.hotkey_events.try_recv() {
            match event {
                HotkeyEvent::TogglePassThrough => {
                    self.set_screen_unlocked(ctx, !self.pass_through);
                }
            }
        }
    }

    fn set_screen_unlocked(&mut self, ctx: &Context, unlocked: bool) {
        self.pass_through = unlocked;
        self.drag_mode = DragMode::None;
        self.shape_menu_open = false;
        self.close_menu_open = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(unlocked));
        self.status = if unlocked {
            "Screen unlocked. Use your apps normally. Press F8 to edit.".to_owned()
        } else {
            "Edit mode active.".to_owned()
        };
        ctx.request_repaint();
    }

    fn poll_recording(&mut self) {
        let Some(receiver) = &self.recording_result else {
            return;
        };

        match receiver.try_recv() {
            Ok(Ok(path)) => {
                self.recording = false;
                self.recording_stop = None;
                self.recording_result = None;
                self.status = format!("Recording saved: {}", path.display());
            }
            Ok(Err(error)) => {
                self.recording = false;
                self.recording_stop = None;
                self.recording_result = None;
                self.status = format!("Recording failed: {error}");
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.recording = false;
                self.recording_stop = None;
                self.recording_result = None;
                self.status = "Recording failed: recorder stopped".to_owned();
            }
        }
    }

    fn start_recording(&mut self, ctx: &Context) {
        if self.recording {
            return;
        }

        let crop = match self.recording_crop() {
            Ok(crop) => crop,
            Err(error) => {
                self.status = error;
                return;
            }
        };
        let output_path = default_recording_path();
        let stop = Arc::new(AtomicBool::new(false));
        let request = RecordingRequest {
            crop,
            fps: 8,
            output_path,
            stop: Arc::clone(&stop),
        };
        let (sender, receiver) = mpsc::channel();
        let repaint_ctx = ctx.clone();

        self.recording = true;
        self.recording_stop = Some(stop);
        self.recording_result = Some(receiver);
        self.status = "Recording selected area...".to_owned();

        thread::spawn(move || {
            let result = record_gif(request);
            let _ = sender.send(result);
            repaint_ctx.request_repaint();
        });
    }

    fn stop_recording(&mut self) {
        if let Some(stop) = &self.recording_stop {
            stop.store(true, Ordering::Relaxed);
            self.status = "Stopping recording...".to_owned();
        }
    }

    fn recording_crop(&self) -> Result<crate::models::ImageCrop, String> {
        let inside_mask = self.drawn_mask()?;
        let Some(base) = &self.screenshot else {
            return Err("capture a screenshot first".to_owned());
        };

        mask_bounds(&inside_mask, base.width)
            .ok_or_else(|| "draw an area to record first".to_owned())
    }

    fn show_floating_toolbar(&mut self, ctx: &Context) {
        let mut clear_clicked = false;
        let mut record_clicked = false;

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
                            let tool_response =
                                active_tool_button(ui, self.current_tool, self.shape_menu_open);
                            self.update_shape_menu_state(
                                ctx,
                                tool_response.rect,
                                TOOLBAR_SIDE_MARGIN,
                                TOOLBAR_SHAPE_BRANCH_WIDTH,
                            );

                            ui.add_space(8.0);
                            vertical_divider(ui);
                            ui.add_space(8.0);

                            if fill_mode_button(ui, self.fill_mode).clicked() {
                                self.fill_mode = match self.fill_mode {
                                    FillMode::Inside => FillMode::Outside,
                                    FillMode::Outside => FillMode::Inside,
                                };
                                self.preview_dirty = true;
                            }

                            ui.add_space(8.0);
                            vertical_divider(ui);
                            ui.add_space(8.0);

                            let record_action = if self.recording {
                                ToolbarAction::StopRecording
                            } else {
                                ToolbarAction::Record
                            };
                            if action_button(ui, record_action).clicked() {
                                record_clicked = true;
                            }

                            let close_response = action_button(ui, ToolbarAction::Close);
                            self.update_close_menu_state(ctx, close_response.rect);
                            if close_response.clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });

                        if self.status.starts_with("Clipboard copy failed")
                            || self.status.starts_with("Capture failed")
                        {
                            ui.label(egui::RichText::new(&self.status).color(Color32::LIGHT_RED));
                        }
                    });
            });

        clear_clicked = self.show_close_dropdown(ctx) || clear_clicked;

        if clear_clicked {
            self.clear_drawings();
        }

        if record_clicked {
            if self.recording {
                self.stop_recording();
            } else {
                self.start_recording(ctx);
            }
        }

        self.show_shape_tool_dropdown(ctx);
    }

    fn update_close_menu_state(&mut self, ctx: &Context, close_rect: Rect) {
        let pointer = ctx.input(|input| input.pointer.hover_pos());
        let over_button = pointer.is_some_and(|pos| close_rect.contains(pos));
        let over_menu = pointer.is_some_and(|pos| {
            self.close_menu_rect
                .is_some_and(|menu_rect| menu_rect.contains(pos))
        });

        self.close_menu_open = over_button || over_menu;
        if over_button {
            self.close_menu_anchor = Some(Rect::from_min_max(
                Pos2::new(close_rect.left() - TOOLBAR_SIDE_MARGIN, close_rect.top()),
                Pos2::new(
                    close_rect.right() + TOOLBAR_SIDE_MARGIN,
                    close_rect.bottom(),
                ),
            ));
        }
        if !self.close_menu_open {
            self.close_menu_anchor = None;
            self.close_menu_rect = None;
        }
    }

    fn show_close_dropdown(&mut self, ctx: &Context) -> bool {
        if !self.close_menu_open {
            return false;
        }

        let Some(anchor) = self.close_menu_anchor else {
            return false;
        };

        let mut clicked = false;

        let area_response = egui::Area::new(egui::Id::new("clear_under_close"))
            .fixed_pos(Pos2::new(anchor.left(), anchor.bottom()))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::default()
                    .fill(Color32::from_rgb(26, 26, 24))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(76, 74, 68)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(9, 7))
                    .show(ui, |ui| {
                        ui.set_min_width(anchor.width() - 18.0);
                        if action_button(ui, ToolbarAction::Undo).clicked() {
                            clicked = true;
                        }
                    });
            });

        self.close_menu_rect = Some(area_response.response.rect);

        clicked
    }

    fn clear_drawings(&mut self) {
        self.shapes.clear();
        self.active_shape = None;
        self.drag_mode = DragMode::None;
        self.selected_shape = None;
        self.preview_dirty = true;
    }

    fn update_shape_menu_state(
        &mut self,
        ctx: &Context,
        tool_rect: Rect,
        left_bleed: f32,
        branch_width: f32,
    ) {
        let pointer = ctx.input(|input| input.pointer.hover_pos());
        let over_button = pointer.is_some_and(|pos| tool_rect.contains(pos));
        let over_menu = pointer.is_some_and(|pos| {
            self.shape_menu_rect
                .is_some_and(|menu_rect| menu_rect.contains(pos))
        });

        self.shape_menu_open = over_button || over_menu;
        if over_button {
            self.shape_menu_anchor = Some(Rect::from_min_max(
                Pos2::new(tool_rect.left() - left_bleed, tool_rect.top()),
                Pos2::new(
                    tool_rect.left() - left_bleed + branch_width,
                    tool_rect.bottom(),
                ),
            ));
        }
        if !self.shape_menu_open {
            self.shape_menu_anchor = None;
            self.shape_menu_rect = None;
        }
    }

    fn show_shape_tool_dropdown(&mut self, ctx: &Context) {
        if !self.shape_menu_open {
            return;
        }

        let Some(anchor) = self.shape_menu_anchor else {
            return;
        };
        let mut selected_tool = None;
        let area_response = egui::Area::new(egui::Id::new("shape_tool_dropdown"))
            .fixed_pos(Pos2::new(anchor.left(), anchor.bottom()))
            .order(egui::Order::Tooltip)
            .show(ctx, |ui| {
                Frame::default()
                    .fill(Color32::from_rgb(26, 26, 24))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(76, 74, 68)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(9, 7))
                    .show(ui, |ui| {
                        ui.set_min_width(anchor.width() - 18.0);
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 10.0);
                        ui.vertical(|ui| {
                            for tool in [
                                DrawingTool::Freehand,
                                DrawingTool::Rectangle,
                                DrawingTool::Ellipse,
                            ]
                            .into_iter()
                            .filter(|tool| *tool != self.current_tool)
                            {
                                if tool_dropdown_button(ui, tool, self.current_tool).clicked() {
                                    selected_tool = Some(tool);
                                }
                            }
                        });
                    });
            });

        self.shape_menu_rect = Some(area_response.response.rect);

        if let Some(tool) = selected_tool {
            self.select_tool(tool);
            self.shape_menu_open = false;
            self.shape_menu_anchor = None;
            self.shape_menu_rect = None;
        }
    }
}

fn shape_is_valid(shape: &DrawShape) -> bool {
    match shape {
        DrawShape::Freehand { points, .. } => points.len() > 1,
        DrawShape::Rectangle { start, end, .. } | DrawShape::Ellipse { start, end, .. } => {
            start.distance(*end) >= 4.0
        }
    }
}

fn image_to_screen(pos: Pos2, rect: Rect, scale: f32) -> Pos2 {
    Pos2::new(rect.min.x + pos.x * scale, rect.min.y + pos.y * scale)
}

fn resize_cursor(handle: ResizeHandle) -> CursorIcon {
    match handle {
        ResizeHandle::TopLeft => CursorIcon::ResizeNorthWest,
        ResizeHandle::Top => CursorIcon::ResizeNorth,
        ResizeHandle::TopRight => CursorIcon::ResizeNorthEast,
        ResizeHandle::Right => CursorIcon::ResizeEast,
        ResizeHandle::BottomRight => CursorIcon::ResizeSouthEast,
        ResizeHandle::Bottom => CursorIcon::ResizeSouth,
        ResizeHandle::BottomLeft => CursorIcon::ResizeSouthWest,
        ResizeHandle::Left => CursorIcon::ResizeWest,
    }
}

#[derive(Clone, Copy)]
enum MiniActionIcon {
    Copy,
    Paste,
    Remove,
}

fn mini_action_button(ui: &mut egui::Ui, icon: MiniActionIcon, tooltip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(36.0, 32.0), Sense::click());
    let fill = if response.hovered() {
        Color32::from_rgb(50, 49, 44)
    } else {
        Color32::from_rgb(38, 38, 35)
    };

    ui.painter().rect_filled(rect, 7.0, fill);
    ui.painter().rect_stroke(
        rect,
        7.0,
        Stroke::new(1.0, Color32::from_rgb(82, 80, 73)),
        egui::StrokeKind::Middle,
    );
    paint_mini_action_icon(ui.painter(), rect, icon);

    response.on_hover_text(tooltip)
}

fn paint_mini_action_icon(painter: &Painter, rect: Rect, icon: MiniActionIcon) {
    let color = Color32::WHITE;
    let stroke = Stroke::new(1.7, color);
    let center = rect.center();

    match icon {
        MiniActionIcon::Copy => {
            let back = Rect::from_min_size(
                Pos2::new(center.x - 8.0, center.y - 5.0),
                Vec2::new(11.0, 13.0),
            );
            let front = Rect::from_min_size(
                Pos2::new(center.x - 3.0, center.y - 9.0),
                Vec2::new(11.0, 13.0),
            );
            painter.rect_stroke(back, 1.5, stroke, egui::StrokeKind::Middle);
            painter.rect_filled(front, 1.5, Color32::from_rgb(38, 38, 35));
            painter.rect_stroke(front, 1.5, stroke, egui::StrokeKind::Middle);
        }
        MiniActionIcon::Paste => {
            let board = Rect::from_min_size(
                Pos2::new(center.x - 7.0, center.y - 6.0),
                Vec2::new(14.0, 14.0),
            );
            painter.rect_stroke(board, 1.5, stroke, egui::StrokeKind::Middle);
            painter.line_segment(
                [
                    Pos2::new(center.x - 3.5, center.y - 9.0),
                    Pos2::new(center.x + 3.5, center.y - 9.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - 3.5, center.y - 9.0),
                    Pos2::new(center.x - 5.0, center.y - 5.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + 3.5, center.y - 9.0),
                    Pos2::new(center.x + 5.0, center.y - 5.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - 3.5, center.y + 1.0),
                    Pos2::new(center.x + 3.5, center.y + 1.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - 3.5, center.y + 5.0),
                    Pos2::new(center.x + 3.5, center.y + 5.0),
                ],
                stroke,
            );
        }
        MiniActionIcon::Remove => {
            let lid_y = center.y - 8.0;
            painter.line_segment(
                [
                    Pos2::new(center.x - 8.0, lid_y),
                    Pos2::new(center.x + 8.0, lid_y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - 3.0, lid_y - 4.0),
                    Pos2::new(center.x + 3.0, lid_y - 4.0),
                ],
                stroke,
            );
            let bin = Rect::from_min_max(
                Pos2::new(center.x - 6.0, center.y - 4.0),
                Pos2::new(center.x + 6.0, center.y + 9.0),
            );
            painter.rect_stroke(bin, 1.5, stroke, egui::StrokeKind::Middle);
            painter.line_segment(
                [
                    Pos2::new(center.x - 2.0, center.y - 1.0),
                    Pos2::new(center.x - 2.0, center.y + 6.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + 2.0, center.y - 1.0),
                    Pos2::new(center.x + 2.0, center.y + 6.0),
                ],
                stroke,
            );
        }
    }
}

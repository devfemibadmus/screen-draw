use eframe::egui::{
    self, Color32, CornerRadius, Painter, Pos2, Rect, Response, RichText, Sense, Stroke, Ui, Vec2,
};

use crate::models::{DrawingTool, FillMode};

#[derive(Clone, Copy)]
pub enum ToolbarAction {
    Record,
    StopRecording,
    Undo,
    Close,
}

#[derive(Clone, Copy)]
enum ToolbarIcon {
    Freehand,
    Square,
    Circle,
    Fill,
    Record,
    StopRecording,
    Clear,
    Close,
}

pub fn active_tool_button(ui: &mut Ui, tool: DrawingTool, menu_open: bool) -> Response {
    let (icon, tooltip) = match tool {
        DrawingTool::Freehand => (ToolbarIcon::Freehand, "Free hand"),
        DrawingTool::Rectangle => (ToolbarIcon::Square, "Square"),
        DrawingTool::Ellipse => (ToolbarIcon::Circle, "Circle"),
    };
    let _ = menu_open;
    icon_button_with_radius(ui, icon, tooltip, true, CornerRadius::same(7))
}

pub fn tool_dropdown_button(ui: &mut Ui, tool: DrawingTool, current_tool: DrawingTool) -> Response {
    let (icon, tooltip) = match tool {
        DrawingTool::Freehand => (ToolbarIcon::Freehand, "Free hand"),
        DrawingTool::Rectangle => (ToolbarIcon::Square, "Square"),
        DrawingTool::Ellipse => (ToolbarIcon::Circle, "Circle"),
    };
    icon_button(ui, icon, tooltip, current_tool == tool)
}

pub fn action_button(ui: &mut Ui, action: ToolbarAction) -> Response {
    let (icon, tooltip) = match action {
        ToolbarAction::Record => (ToolbarIcon::Record, "Record"),
        ToolbarAction::StopRecording => (ToolbarIcon::StopRecording, "Stop recording"),
        ToolbarAction::Undo => (ToolbarIcon::Clear, "Clear"),
        ToolbarAction::Close => (ToolbarIcon::Close, "Close"),
    };

    icon_button(ui, icon, tooltip, false)
}

pub fn fill_mode_button(ui: &mut Ui, fill_mode: FillMode) -> Response {
    let selected = fill_mode == FillMode::Inside;
    let tooltip = if selected {
        "Fill inside"
    } else {
        "No fill inside"
    };

    fill_icon_button(ui, ToolbarIcon::Fill, tooltip, selected)
}

pub fn vertical_divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 28.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, 0.5, Color32::from_rgb(70, 68, 62));
}

fn icon_button(ui: &mut Ui, icon: ToolbarIcon, tooltip: &str, selected: bool) -> Response {
    icon_button_with_radius(ui, icon, tooltip, selected, CornerRadius::same(7))
}

fn icon_button_with_radius(
    ui: &mut Ui,
    icon: ToolbarIcon,
    tooltip: &str,
    selected: bool,
    radius: CornerRadius,
) -> Response {
    icon_button_with_size_radius(ui, icon, tooltip, selected, Vec2::new(40.0, 36.0), radius)
}

fn icon_button_with_size_radius(
    ui: &mut Ui,
    icon: ToolbarIcon,
    tooltip: &str,
    selected: bool,
    size: Vec2,
    radius: CornerRadius,
) -> Response {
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

    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if response.hovered() && !selected {
        Color32::from_rgb(50, 49, 44)
    } else {
        fill
    };

    ui.painter().rect_filled(rect, radius, fill);
    ui.painter()
        .rect_stroke(rect, radius, stroke, egui::StrokeKind::Middle);
    paint_toolbar_icon(ui.painter(), rect, icon);

    response.on_hover_text(RichText::new(tooltip))
}

fn fill_icon_button(ui: &mut Ui, icon: ToolbarIcon, tooltip: &str, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(40.0, 36.0), Sense::click());
    let fill = if response.hovered() {
        Color32::from_rgb(50, 49, 44)
    } else {
        Color32::from_rgb(38, 38, 35)
    };
    let stroke = if selected {
        Stroke::new(1.4, Color32::from_rgb(255, 184, 94))
    } else {
        Stroke::new(1.0, Color32::from_rgb(82, 80, 73))
    };

    ui.painter().rect_filled(rect, 7.0, fill);
    ui.painter()
        .rect_stroke(rect, 7.0, stroke, egui::StrokeKind::Middle);
    let icon_color = if selected {
        Color32::from_rgb(255, 184, 94)
    } else {
        Color32::WHITE
    };
    paint_toolbar_icon_with_color(ui.painter(), rect, icon, icon_color);

    response.on_hover_text(RichText::new(tooltip))
}

fn paint_toolbar_icon(painter: &Painter, rect: Rect, icon: ToolbarIcon) {
    paint_toolbar_icon_with_color(painter, rect, icon, Color32::WHITE);
}

fn paint_toolbar_icon_with_color(painter: &Painter, rect: Rect, icon: ToolbarIcon, color: Color32) {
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
        ToolbarIcon::Fill => {
            let outer = Rect::from_center_size(center, Vec2::new(18.0, 18.0));
            painter.rect_stroke(outer, 2.0, stroke, egui::StrokeKind::Middle);
            if color != Color32::WHITE {
                painter.rect_filled(outer.shrink(4.0), 1.5, color);
            }
        }
        ToolbarIcon::Record => {
            painter.circle_stroke(center, 9.0, stroke);
            painter.circle_filled(center, 5.0, Color32::from_rgb(255, 82, 82));
        }
        ToolbarIcon::StopRecording => {
            painter.circle_stroke(center, 9.0, stroke);
            painter.rect_filled(
                Rect::from_center_size(center, Vec2::new(9.0, 9.0)),
                1.5,
                Color32::from_rgb(255, 82, 82),
            );
        }
        ToolbarIcon::Clear => {
            let board = Rect::from_center_size(center, Vec2::new(17.0, 17.0));
            painter.rect_stroke(board, 2.0, stroke, egui::StrokeKind::Middle);
            painter.line_segment(
                [board.left_top(), board.right_bottom()],
                Stroke::new(1.6, color),
            );
            painter.line_segment(
                [board.right_top(), board.left_bottom()],
                Stroke::new(1.6, color),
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

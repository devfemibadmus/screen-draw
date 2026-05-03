use eframe::egui::{
    self, Color32, Painter, Pos2, Rect, Response, RichText, Sense, Stroke, Ui, Vec2,
};

use crate::models::{DrawingTool, FillMode};

#[derive(Clone, Copy)]
pub enum ToolbarAction {
    Undo,
    Close,
}

#[derive(Clone, Copy)]
enum ToolbarIcon {
    Freehand,
    Square,
    Circle,
    FillInside,
    FillOutside,
    Undo,
    Close,
}

pub fn tool_button(ui: &mut Ui, tool: DrawingTool, current_tool: DrawingTool) -> Response {
    let (icon, tooltip) = match tool {
        DrawingTool::Freehand => (ToolbarIcon::Freehand, "Free hand"),
        DrawingTool::Rectangle => (ToolbarIcon::Square, "Square"),
        DrawingTool::Ellipse => (ToolbarIcon::Circle, "Circle"),
    };

    icon_button(ui, icon, tooltip, current_tool == tool)
}

pub fn action_button(ui: &mut Ui, action: ToolbarAction) -> Response {
    let (icon, tooltip) = match action {
        ToolbarAction::Undo => (ToolbarIcon::Undo, "Undo"),
        ToolbarAction::Close => (ToolbarIcon::Close, "Close"),
    };

    icon_button(ui, icon, tooltip, false)
}

pub fn fill_mode_button(ui: &mut Ui, fill_mode: FillMode) -> Response {
    let (icon, tooltip) = match fill_mode {
        FillMode::Inside => (ToolbarIcon::FillInside, "PNG captures inside shape"),
        FillMode::Outside => (ToolbarIcon::FillOutside, "PNG captures outside shape"),
    };

    icon_button(ui, icon, tooltip, true)
}

pub fn vertical_divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 28.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, 0.5, Color32::from_rgb(70, 68, 62));
}

fn icon_button(ui: &mut Ui, icon: ToolbarIcon, tooltip: &str, selected: bool) -> Response {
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

    response.on_hover_text(RichText::new(tooltip))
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
        ToolbarIcon::FillInside => {
            painter.circle_stroke(center, 9.0, stroke);
            painter.circle_filled(center, 4.0, Color32::WHITE);
        }
        ToolbarIcon::FillOutside => {
            painter.circle_filled(center, 9.0, Color32::WHITE);
            painter.circle_filled(center, 4.5, Color32::from_rgb(196, 116, 42));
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

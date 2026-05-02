use eframe::egui::{self, Color32, Painter, Pos2, Rect, Stroke};

use crate::models::{DrawStroke, ScreenshotImage};

pub fn screen_to_image(pos: Pos2, rect: Rect, scale: f32) -> Pos2 {
    Pos2::new((pos.x - rect.min.x) / scale, (pos.y - rect.min.y) / scale)
}

pub fn paint_stroke(painter: &Painter, rect: Rect, scale: f32, stroke: &DrawStroke) {
    let points: Vec<Pos2> = stroke
        .points
        .iter()
        .map(|pos| image_to_screen(*pos, rect, scale))
        .collect();
    painter.add(egui::Shape::line(
        points,
        Stroke::new(stroke.width * scale, stroke.color),
    ));
}

pub fn draw_stroke(image: &mut ScreenshotImage, stroke: &DrawStroke) {
    for segment in stroke.points.windows(2) {
        draw_line(image, segment[0], segment[1], stroke.color, stroke.width);
    }
}

pub fn mark_stroke(
    mask: &mut [bool],
    image_width: usize,
    image_height: usize,
    stroke: &DrawStroke,
) {
    for segment in stroke.points.windows(2) {
        mark_line(
            mask,
            image_width,
            image_height,
            segment[0],
            segment[1],
            stroke.width,
        );
    }
}

pub fn mark_filled_stroke(
    mask: &mut [bool],
    image_width: usize,
    image_height: usize,
    stroke: &DrawStroke,
) {
    if stroke.points.len() < 3 {
        mark_stroke(mask, image_width, image_height, stroke);
        return;
    }

    let Some((left, top, right, bottom)) = stroke_bounds(image_width, image_height, stroke) else {
        return;
    };

    for y in top..=bottom {
        for x in left..=right {
            let point = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
            if point_in_polygon(point, &stroke.points) {
                mask[y * image_width + x] = true;
            }
        }
    }

    mark_stroke(mask, image_width, image_height, stroke);
}

fn image_to_screen(pos: Pos2, rect: Rect, scale: f32) -> Pos2 {
    Pos2::new(rect.min.x + pos.x * scale, rect.min.y + pos.y * scale)
}

fn draw_line(image: &mut ScreenshotImage, from: Pos2, to: Pos2, color: Color32, width: f32) {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let distance = (dx * dx + dy * dy).sqrt().max(1.0);
    let steps = distance.ceil() as i32;

    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        let x = from.x + dx * t;
        let y = from.y + dy * t;
        draw_circle(image, x, y, color, width / 2.0);
    }
}

fn mark_line(
    mask: &mut [bool],
    image_width: usize,
    image_height: usize,
    from: Pos2,
    to: Pos2,
    width: f32,
) {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let distance = (dx * dx + dy * dy).sqrt().max(1.0);
    let steps = distance.ceil() as i32;

    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        let x = from.x + dx * t;
        let y = from.y + dy * t;
        mark_circle(mask, image_width, image_height, x, y, width / 2.0);
    }
}

fn draw_circle(
    image: &mut ScreenshotImage,
    center_x: f32,
    center_y: f32,
    color: Color32,
    radius: f32,
) {
    let radius = radius.max(0.5);
    let min_x = (center_x - radius).floor() as i32;
    let max_x = (center_x + radius).ceil() as i32;
    let min_y = (center_y - radius).floor() as i32;
    let max_y = (center_y + radius).ceil() as i32;
    let radius_sq = radius * radius;

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            if x < 0 || y < 0 || x >= image.width as i32 || y >= image.height as i32 {
                continue;
            }

            let dx = x as f32 - center_x;
            let dy = y as f32 - center_y;
            if dx * dx + dy * dy > radius_sq {
                continue;
            }

            let index = (y as usize * image.width + x as usize) * 4;
            image.rgba[index] = color.r();
            image.rgba[index + 1] = color.g();
            image.rgba[index + 2] = color.b();
            image.rgba[index + 3] = color.a();
        }
    }
}

fn mark_circle(
    mask: &mut [bool],
    image_width: usize,
    image_height: usize,
    center_x: f32,
    center_y: f32,
    radius: f32,
) {
    let radius = radius.max(0.5);
    let min_x = (center_x - radius).floor() as i32;
    let max_x = (center_x + radius).ceil() as i32;
    let min_y = (center_y - radius).floor() as i32;
    let max_y = (center_y + radius).ceil() as i32;
    let radius_sq = radius * radius;

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            if x < 0 || y < 0 || x >= image_width as i32 || y >= image_height as i32 {
                continue;
            }

            let dx = x as f32 - center_x;
            let dy = y as f32 - center_y;
            if dx * dx + dy * dy > radius_sq {
                continue;
            }

            mask[y as usize * image_width + x as usize] = true;
        }
    }
}

fn stroke_bounds(
    image_width: usize,
    image_height: usize,
    stroke: &DrawStroke,
) -> Option<(usize, usize, usize, usize)> {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let padding = stroke.width / 2.0 + 2.0;

    for point in &stroke.points {
        min_x = min_x.min(point.x);
        min_y = min_y.min(point.y);
        max_x = max_x.max(point.x);
        max_y = max_y.max(point.y);
    }

    if !min_x.is_finite() {
        return None;
    }

    let left = (min_x - padding).floor().max(0.0) as usize;
    let top = (min_y - padding).floor().max(0.0) as usize;
    let right = (max_x + padding).ceil().min((image_width - 1) as f32) as usize;
    let bottom = (max_y + padding).ceil().min((image_height - 1) as f32) as usize;

    Some((left, top, right, bottom))
}

fn point_in_polygon(point: Pos2, polygon: &[Pos2]) -> bool {
    let mut inside = false;
    let mut previous = polygon.len() - 1;

    for current in 0..polygon.len() {
        let current_point = polygon[current];
        let previous_point = polygon[previous];
        let crosses_y = (current_point.y > point.y) != (previous_point.y > point.y);

        if crosses_y {
            let slope_x = (previous_point.x - current_point.x) * (point.y - current_point.y)
                / (previous_point.y - current_point.y)
                + current_point.x;

            if point.x < slope_x {
                inside = !inside;
            }
        }

        previous = current;
    }

    inside
}

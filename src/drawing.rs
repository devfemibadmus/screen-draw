use eframe::egui::{self, Painter, Pos2, Rect, Stroke, Vec2};

use crate::models::{DrawShape, ResizeHandle};

pub fn screen_to_image(pos: Pos2, rect: Rect, scale: f32) -> Pos2 {
    Pos2::new((pos.x - rect.min.x) / scale, (pos.y - rect.min.y) / scale)
}

pub fn paint_shape(painter: &Painter, rect: Rect, scale: f32, shape: &DrawShape) {
    match shape {
        DrawShape::Freehand { points, style } => {
            let points: Vec<Pos2> = smooth_freehand_points(points)
                .iter()
                .map(|pos| image_to_screen(*pos, rect, scale))
                .collect();
            painter.add(egui::Shape::line(
                points,
                Stroke::new(style.width * scale, style.color),
            ));
        }
        DrawShape::Rectangle { start, end, style } => {
            painter.rect_stroke(
                Rect::from_two_pos(
                    image_to_screen(*start, rect, scale),
                    image_to_screen(*end, rect, scale),
                ),
                0.0,
                Stroke::new(style.width * scale, style.color),
                egui::StrokeKind::Middle,
            );
        }
        DrawShape::Ellipse { start, end, style } => {
            let points = ellipse_points(*start, *end, 96)
                .into_iter()
                .map(|pos| image_to_screen(pos, rect, scale))
                .collect();
            painter.add(egui::Shape::closed_line(
                points,
                Stroke::new(style.width * scale, style.color),
            ));
        }
    }
}

pub fn mark_filled_shape(
    mask: &mut [bool],
    image_width: usize,
    image_height: usize,
    shape: &DrawShape,
) {
    match shape {
        DrawShape::Freehand { points, style } => {
            let points = smooth_freehand_points(points);
            if freehand_forms_closed_area(&points, style.width) {
                mark_polygon(mask, image_width, image_height, &points, style.width);
            }
            mark_polyline(mask, image_width, image_height, &points, style.width);
        }
        DrawShape::Rectangle { start, end, style } => {
            mark_rect(
                mask,
                image_width,
                image_height,
                Rect::from_two_pos(*start, *end),
            );
            draw_shape_outline_to_mask(mask, image_width, image_height, shape, style.width);
        }
        DrawShape::Ellipse { start, end, style } => {
            mark_ellipse(mask, image_width, image_height, *start, *end);
            draw_shape_outline_to_mask(mask, image_width, image_height, shape, style.width);
        }
    }
}

pub fn mark_joined_freehand_selection(
    mask: &mut [bool],
    image_width: usize,
    image_height: usize,
    shapes: impl Iterator<Item = DrawShape>,
) {
    for shape in shapes {
        if let DrawShape::Freehand { points, style } = shape {
            let points = smooth_freehand_points(&points);
            if freehand_forms_closed_area(&points, style.width) {
                mark_polygon(mask, image_width, image_height, &points, style.width);
            }
            mark_polyline(mask, image_width, image_height, &points, style.width);
        }
    }
}

pub fn translate_shape(shape: &mut DrawShape, delta: Vec2) {
    match shape {
        DrawShape::Freehand { points, .. } => {
            for point in points {
                *point += delta;
            }
        }
        DrawShape::Rectangle { start, end, .. } | DrawShape::Ellipse { start, end, .. } => {
            *start += delta;
            *end += delta;
        }
    }
}

pub fn shape_bounds(shape: &DrawShape) -> Option<Rect> {
    match shape {
        DrawShape::Freehand { points, .. } => {
            let first = points.first()?;
            let mut min_x = first.x;
            let mut min_y = first.y;
            let mut max_x = first.x;
            let mut max_y = first.y;

            for point in points {
                min_x = min_x.min(point.x);
                min_y = min_y.min(point.y);
                max_x = max_x.max(point.x);
                max_y = max_y.max(point.y);
            }

            Some(Rect::from_min_max(
                Pos2::new(min_x, min_y),
                Pos2::new(max_x, max_y),
            ))
        }
        DrawShape::Rectangle { start, end, .. } | DrawShape::Ellipse { start, end, .. } => {
            Some(Rect::from_two_pos(*start, *end))
        }
    }
}

pub fn resize_shape(shape: &mut DrawShape, handle: ResizeHandle, pointer: Pos2) {
    let Some(bounds) = shape_bounds(shape) else {
        return;
    };

    let mut left = bounds.left();
    let mut right = bounds.right();
    let mut top = bounds.top();
    let mut bottom = bounds.bottom();

    match handle {
        ResizeHandle::TopLeft => {
            left = pointer.x;
            top = pointer.y;
        }
        ResizeHandle::Top => top = pointer.y,
        ResizeHandle::TopRight => {
            right = pointer.x;
            top = pointer.y;
        }
        ResizeHandle::Right => right = pointer.x,
        ResizeHandle::BottomRight => {
            right = pointer.x;
            bottom = pointer.y;
        }
        ResizeHandle::Bottom => bottom = pointer.y,
        ResizeHandle::BottomLeft => {
            left = pointer.x;
            bottom = pointer.y;
        }
        ResizeHandle::Left => left = pointer.x,
    }

    let new_bounds = normalized_rect(left, top, right, bottom);
    apply_bounds(shape, bounds, new_bounds);
}

pub fn hit_test_shape(shape: &DrawShape, point: Pos2) -> bool {
    match shape {
        DrawShape::Freehand { points, style } => {
            let points = smooth_freehand_points(points);
            if freehand_forms_closed_area(&points, style.width) && point_in_polygon(point, &points)
            {
                return true;
            }

            points.windows(2).any(|segment| {
                distance_to_segment(point, segment[0], segment[1]) <= style.width.max(10.0)
            })
        }
        DrawShape::Rectangle { start, end, .. } => Rect::from_two_pos(*start, *end).contains(point),
        DrawShape::Ellipse { start, end, .. } => point_in_ellipse(point, *start, *end),
    }
}

pub fn resize_handle_at(shape: &DrawShape, point: Pos2, tolerance: f32) -> Option<ResizeHandle> {
    let bounds = shape_bounds(shape)?;

    ResizeHandle::ALL
        .into_iter()
        .find(|handle| handle_position(bounds, *handle).distance(point) <= tolerance)
}

pub fn handle_position(bounds: Rect, handle: ResizeHandle) -> Pos2 {
    match handle {
        ResizeHandle::TopLeft => bounds.left_top(),
        ResizeHandle::Top => Pos2::new(bounds.center().x, bounds.top()),
        ResizeHandle::TopRight => bounds.right_top(),
        ResizeHandle::Right => Pos2::new(bounds.right(), bounds.center().y),
        ResizeHandle::BottomRight => bounds.right_bottom(),
        ResizeHandle::Bottom => Pos2::new(bounds.center().x, bounds.bottom()),
        ResizeHandle::BottomLeft => bounds.left_bottom(),
        ResizeHandle::Left => Pos2::new(bounds.left(), bounds.center().y),
    }
}

fn image_to_screen(pos: Pos2, rect: Rect, scale: f32) -> Pos2 {
    Pos2::new(rect.min.x + pos.x * scale, rect.min.y + pos.y * scale)
}

fn normalized_rect(left: f32, top: f32, right: f32, bottom: f32) -> Rect {
    Rect::from_min_max(
        Pos2::new(left.min(right), top.min(bottom)),
        Pos2::new(left.max(right), top.max(bottom)),
    )
}

fn apply_bounds(shape: &mut DrawShape, old_bounds: Rect, new_bounds: Rect) {
    match shape {
        DrawShape::Freehand { points, .. } => {
            let old_width = old_bounds.width().max(1.0);
            let old_height = old_bounds.height().max(1.0);

            for point in points {
                let x_ratio = (point.x - old_bounds.left()) / old_width;
                let y_ratio = (point.y - old_bounds.top()) / old_height;
                point.x = new_bounds.left() + x_ratio * new_bounds.width();
                point.y = new_bounds.top() + y_ratio * new_bounds.height();
            }
        }
        DrawShape::Rectangle { start, end, .. } | DrawShape::Ellipse { start, end, .. } => {
            *start = new_bounds.left_top();
            *end = new_bounds.right_bottom();
        }
    }
}

fn draw_shape_outline_to_mask(
    mask: &mut [bool],
    image_width: usize,
    image_height: usize,
    shape: &DrawShape,
    width: f32,
) {
    match shape {
        DrawShape::Rectangle { start, end, .. } => {
            let rect = Rect::from_two_pos(*start, *end);
            let points = vec![
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
                rect.left_top(),
            ];
            mark_polyline(mask, image_width, image_height, &points, width);
        }
        DrawShape::Ellipse { start, end, .. } => {
            let mut points = ellipse_points(*start, *end, 160);
            if let Some(first) = points.first().copied() {
                points.push(first);
            }
            mark_polyline(mask, image_width, image_height, &points, width);
        }
        DrawShape::Freehand { points, .. } => {
            let points = smooth_freehand_points(points);
            mark_polyline(mask, image_width, image_height, &points, width)
        }
    }
}

fn mark_polyline(
    mask: &mut [bool],
    image_width: usize,
    image_height: usize,
    points: &[Pos2],
    width: f32,
) {
    for segment in points.windows(2) {
        mark_line(
            mask,
            image_width,
            image_height,
            segment[0],
            segment[1],
            width,
        );
    }
}

fn mark_polygon(
    mask: &mut [bool],
    image_width: usize,
    image_height: usize,
    points: &[Pos2],
    width: f32,
) {
    let Some(bounds) = polygon_bounds(points, width / 2.0 + 2.0) else {
        return;
    };

    let left = bounds.left().floor().max(0.0) as usize;
    let top = bounds.top().floor().max(0.0) as usize;
    let right = bounds.right().ceil().min((image_width - 1) as f32) as usize;
    let bottom = bounds.bottom().ceil().min((image_height - 1) as f32) as usize;

    for y in top..=bottom {
        for x in left..=right {
            if point_in_polygon(Pos2::new(x as f32 + 0.5, y as f32 + 0.5), points) {
                mask[y * image_width + x] = true;
            }
        }
    }
}

fn mark_rect(mask: &mut [bool], image_width: usize, image_height: usize, rect: Rect) {
    let left = rect.left().floor().max(0.0) as usize;
    let top = rect.top().floor().max(0.0) as usize;
    let right = rect.right().ceil().min((image_width - 1) as f32) as usize;
    let bottom = rect.bottom().ceil().min((image_height - 1) as f32) as usize;

    for y in top..=bottom {
        for x in left..=right {
            mask[y * image_width + x] = true;
        }
    }
}

fn mark_ellipse(
    mask: &mut [bool],
    image_width: usize,
    image_height: usize,
    start: Pos2,
    end: Pos2,
) {
    let rect = Rect::from_two_pos(start, end);
    let left = rect.left().floor().max(0.0) as usize;
    let top = rect.top().floor().max(0.0) as usize;
    let right = rect.right().ceil().min((image_width - 1) as f32) as usize;
    let bottom = rect.bottom().ceil().min((image_height - 1) as f32) as usize;

    for y in top..=bottom {
        for x in left..=right {
            if point_in_ellipse(Pos2::new(x as f32 + 0.5, y as f32 + 0.5), start, end) {
                mask[y * image_width + x] = true;
            }
        }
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
        mark_circle(
            mask,
            image_width,
            image_height,
            from.x + dx * t,
            from.y + dy * t,
            width / 2.0,
        );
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

            let dx = x as f32 + 0.5 - center_x;
            let dy = y as f32 + 0.5 - center_y;
            if dx * dx + dy * dy <= radius_sq {
                mask[y as usize * image_width + x as usize] = true;
            }
        }
    }
}

fn ellipse_points(start: Pos2, end: Pos2, count: usize) -> Vec<Pos2> {
    let rect = Rect::from_two_pos(start, end);
    let center = rect.center();
    let radius_x = rect.width().abs() / 2.0;
    let radius_y = rect.height().abs() / 2.0;

    (0..count)
        .map(|index| {
            let angle = (index as f32 / count as f32) * std::f32::consts::TAU;
            Pos2::new(
                center.x + radius_x * angle.cos(),
                center.y + radius_y * angle.sin(),
            )
        })
        .collect()
}

fn point_in_ellipse(point: Pos2, start: Pos2, end: Pos2) -> bool {
    let rect = Rect::from_two_pos(start, end);
    let center = rect.center();
    let radius_x = (rect.width().abs() / 2.0).max(1.0);
    let radius_y = (rect.height().abs() / 2.0).max(1.0);
    let dx = (point.x - center.x) / radius_x;
    let dy = (point.y - center.y) / radius_y;
    dx * dx + dy * dy <= 1.0
}

fn polygon_bounds(points: &[Pos2], padding: f32) -> Option<Rect> {
    let first = points.first()?;
    let mut min_x = first.x;
    let mut min_y = first.y;
    let mut max_x = first.x;
    let mut max_y = first.y;

    for point in points {
        min_x = min_x.min(point.x);
        min_y = min_y.min(point.y);
        max_x = max_x.max(point.x);
        max_y = max_y.max(point.y);
    }

    Some(Rect::from_min_max(
        Pos2::new(min_x - padding, min_y - padding),
        Pos2::new(max_x + padding, max_y + padding),
    ))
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

fn smooth_freehand_points(points: &[Pos2]) -> Vec<Pos2> {
    if points.len() < 2 {
        return points.to_vec();
    }

    let mut smoothed = Vec::with_capacity(points.len() * 10);
    smoothed.push(points[0]);

    for index in 0..points.len() - 1 {
        let p0 = points[index.saturating_sub(1)];
        let p1 = points[index];
        let p2 = points[index + 1];
        let p3 = points[(index + 2).min(points.len() - 1)];

        for step in 1..=10 {
            smoothed.push(catmull_rom(p0, p1, p2, p3, step as f32 / 10.0));
        }
    }

    smoothed
}

fn catmull_rom(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, t: f32) -> Pos2 {
    let t2 = t * t;
    let t3 = t2 * t;

    Pos2::new(
        0.5 * ((2.0 * p1.x)
            + (-p0.x + p2.x) * t
            + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2
            + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3),
        0.5 * ((2.0 * p1.y)
            + (-p0.y + p2.y) * t
            + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2
            + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3),
    )
}

fn freehand_forms_closed_area(points: &[Pos2], width: f32) -> bool {
    let Some(first) = points.first() else {
        return false;
    };
    let Some(last) = points.last() else {
        return false;
    };

    points.len() >= 3 && first.distance(*last) <= width.max(12.0)
}

fn distance_to_segment(point: Pos2, start: Pos2, end: Pos2) -> f32 {
    let segment = end - start;
    let length_sq = segment.length_sq();
    if length_sq <= f32::EPSILON {
        return point.distance(start);
    }

    let t = ((point - start).dot(segment) / length_sq).clamp(0.0, 1.0);
    point.distance(start + segment * t)
}

use tiny_skia::{Paint, Path, PathBuilder, PixmapMut, Stroke, Transform};

use crate::color::Color;
use crate::layout::Rect;

/// Draw a filled rounded rectangle onto `pixmap`.
pub fn fill_rounded_rect(
    pixmap: &mut PixmapMut<'_>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
    color: Color,
) {
    let Some(path) = rounded_rect(x, y, width, height, radius) else {
        return;
    };
    let mut paint = Paint::default();
    let skia_color = color.to_skia();
    paint.set_color(skia_color);
    paint.anti_alias = true;

    pixmap.fill_path(
        &path,
        &paint,
        tiny_skia::FillRule::Winding,
        Transform::identity(),
        None,
    );
}

/// Stroke a rounded outline without painting over its interior.
pub fn stroke_rounded_rect(pixmap: &mut PixmapMut<'_>, r: Rect, radius: f32, color: Color) {
    let Some(path) = rounded_rect(r.x, r.y, r.width, r.height, radius) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color.to_skia());
    pixmap.stroke_path(
        &path,
        &paint,
        &Stroke::default(),
        Transform::identity(),
        None,
    );
}

fn rounded_rect(x: f32, y: f32, width: f32, height: f32, radius: f32) -> Option<Path> {
    if width <= 0. || height <= 0. {
        return None;
    }
    let r = radius.min(width / 2.0).min(height / 2.0);

    let mut pb = PathBuilder::new();

    // Start at top-left, after the corner radius.
    pb.move_to(x + r, y);

    // Top edge → top-right corner
    pb.line_to(x + width - r, y);
    pb.quad_to(x + width, y, x + width, y + r);

    // Right edge → bottom-right corner
    pb.line_to(x + width, y + height - r);
    pb.quad_to(x + width, y + height, x + width - r, y + height);

    // Bottom edge → bottom-left corner
    pb.line_to(x + r, y + height);
    pb.quad_to(x, y + height, x, y + height - r);

    // Left edge → top-left corner
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);

    pb.close();

    pb.finish()
}

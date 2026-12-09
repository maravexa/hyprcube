use hyprcube_core::color::Color;
use hyprcube_core::render::fill_rounded_rect;
use hyprcube_core::text::TextRenderer;
use tiny_skia::PixmapMut;

pub const SIDEBAR_WIDTH: f32 = 220.0;
pub const ITEM_HEIGHT: f32 = 48.0;
const ICON_SIZE: f32 = 22.0;
const ICON_LEFT: f32 = 16.0;
const TEXT_LEFT: f32 = 52.0;

/// Paint the sidebar onto the pixmap.
#[allow(clippy::too_many_arguments)] // The sidebar renderer consumes the complete frame palette and geometry.
pub fn paint(
    pixmap: &mut PixmapMut<'_>,
    text_renderer: &mut TextRenderer,
    panels: &[(usize, &str, &str)],
    active_index: usize,
    hover_index: Option<usize>,
    surface_color: Color,
    accent_color: Color,
    foreground_color: Color,
    overlay_color: Color,
    height: f32,
    font_size: f32,
) {
    let font_size = font_size * 1.2;
    // Sidebar background
    fill_rounded_rect(pixmap, 0.0, 0.0, SIDEBAR_WIDTH, height, 0.0, surface_color);

    for (i, (_, title, icon)) in panels.iter().enumerate() {
        let y = i as f32 * ITEM_HEIGHT;

        let active = i == active_index;
        if active || hover_index == Some(i) {
            let weight = if active { 0.18 } else { 0.08 };
            let mix = |a: f32, b: f32| a + (b - a) * weight;
            let fill = Color::new(
                mix(surface_color.r, accent_color.r),
                mix(surface_color.g, accent_color.g),
                mix(surface_color.b, accent_color.b),
                1.,
            );
            fill_rounded_rect(
                pixmap,
                6.,
                y + 3.,
                SIDEBAR_WIDTH - 13.,
                ITEM_HEIGHT - 6.,
                6.,
                fill,
            );
        }
        if active {
            fill_rounded_rect(pixmap, 0., y + 9., 3., ITEM_HEIGHT - 18., 1., accent_color);
        }
        draw_icon(
            pixmap,
            icon,
            ICON_LEFT,
            y + (ITEM_HEIGHT - ICON_SIZE) / 2.,
            foreground_color,
        );
        let text_color = foreground_color;
        let text_y = y + (ITEM_HEIGHT - font_size * 1.3) / 2.0;
        text_renderer.draw_text(
            pixmap,
            title,
            TEXT_LEFT,
            text_y,
            font_size,
            text_color,
            SIDEBAR_WIDTH - TEXT_LEFT - 8.0,
        );
    }

    // Separator line between sidebar and content
    fill_rounded_rect(
        pixmap,
        SIDEBAR_WIDTH - 1.0,
        0.0,
        1.0,
        height,
        0.0,
        overlay_color,
    );
}

/// Small single-stroke glyphs stay legible without an installed icon font.
fn draw_icon(pixmap: &mut PixmapMut<'_>, name: &str, x: f32, y: f32, color: Color) {
    let lines: &[&[(i8, i8)]] = match name {
        "preferences-desktop-theme" => &[
            &[(1, 4), (15, 4)],
            &[(1, 12), (15, 12)],
            &[(5, 1), (5, 7)],
            &[(11, 9), (11, 15)],
        ],
        "preferences-desktop" => &[
            &[(1, 2), (15, 2), (15, 14), (1, 14), (1, 2)],
            &[(7, 2), (7, 14)],
            &[(7, 8), (15, 8)],
        ],
        "input-keyboard" => &[
            &[(0, 3), (16, 3), (16, 13), (0, 13), (0, 3)],
            &[(3, 6), (4, 6)],
            &[(7, 6), (8, 6)],
            &[(11, 6), (12, 6)],
            &[(4, 10), (12, 10)],
        ],
        "preferences-desktop-display" => &[
            &[(1, 1), (15, 1), (15, 11), (1, 11), (1, 1)],
            &[(8, 11), (8, 15)],
            &[(4, 15), (12, 15)],
        ],
        "preferences-desktop-wallpaper" => &[
            &[(1, 2), (15, 2), (15, 14), (1, 14), (1, 2)],
            &[(2, 12), (6, 7), (9, 10), (12, 6), (15, 10)],
        ],
        "application-menu" => &[
            &[(1, 3), (15, 3), (15, 7), (1, 7), (1, 3)],
            &[(1, 10), (15, 10), (15, 14), (1, 14), (1, 10)],
        ],
        "preferences-desktop-screensaver" => &[&[
            (8, 0),
            (10, 6),
            (16, 8),
            (10, 10),
            (8, 16),
            (6, 10),
            (0, 8),
            (6, 6),
            (8, 0),
        ]],
        "document-open-recent" => &[
            &[
                (1, 7),
                (3, 3),
                (7, 1),
                (12, 2),
                (15, 6),
                (15, 10),
                (12, 14),
                (7, 15),
                (3, 13),
            ],
            &[(8, 4), (8, 8), (11, 10)],
        ],
        _ => &[
            &[
                (5, 1),
                (11, 1),
                (15, 5),
                (15, 11),
                (11, 15),
                (5, 15),
                (1, 11),
                (1, 5),
                (5, 1),
            ],
            &[(8, 7), (8, 12)],
            &[(8, 4), (8, 5)],
        ],
    };
    let mut path = tiny_skia::PathBuilder::new();
    for points in lines {
        for (i, (a, b)) in points.iter().enumerate() {
            let (u, v) = (
                x + *a as f32 * ICON_SIZE / 16.,
                y + *b as f32 * ICON_SIZE / 16.,
            );
            if i == 0 {
                path.move_to(u, v);
            } else {
                path.line_to(u, v);
            }
        }
    }
    let mut paint = tiny_skia::Paint::default();
    paint.set_color(color.to_skia());
    if let Some(path) = path.finish() {
        pixmap.stroke_path(
            &path,
            &paint,
            &tiny_skia::Stroke {
                width: 1.9,
                line_cap: tiny_skia::LineCap::Round,
                line_join: tiny_skia::LineJoin::Round,
                ..Default::default()
            },
            Default::default(),
            None,
        );
    }
}

/// Given a y coordinate within the sidebar, return which panel index was hit.
pub fn hit_test(y: f32, panel_count: usize) -> Option<usize> {
    if y < 0.0 {
        return None;
    }
    let index = (y / ITEM_HEIGHT) as usize;
    if index < panel_count {
        Some(index)
    } else {
        None
    }
}

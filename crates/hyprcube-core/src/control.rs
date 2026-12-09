//! Shared Midnight Instrument button and focus rendering.

use tiny_skia::PixmapMut;

use crate::color::Color;
use crate::layout::Rect;
use crate::palette::PaletteColors;
use crate::render::{fill_rounded_rect, stroke_rounded_rect};
use crate::text::RenderContext;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ControlTone {
    #[default]
    Secondary,
    Primary,
    Selected,
    Quiet,
    Danger,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ControlState {
    pub hover: bool,
    pub pressed: bool,
    pub focus: bool,
}

#[derive(Clone, Copy)]
struct ControlAppearance {
    fill: Color,
    ink: Color,
    border: Option<Color>,
    mark: Option<Color>,
}

fn resolve(colors: &PaletteColors, tone: ControlTone, state: ControlState) -> ControlAppearance {
    let parse = |hex| Color::from_hex(hex).unwrap_or(Color::new(0.12, 0.16, 0.24, 1.0));
    let accent = parse(&colors.accent);
    let foreground = parse(&colors.foreground);
    let background = parse(&colors.background);
    let surface = parse(&colors.surface);
    let selection = parse(colors.selection.as_deref().unwrap_or(&colors.surface));
    let urgent = parse(&colors.urgent);
    let border = parse(colors.control_border());
    let (base, ink, border, mark) = match tone {
        ControlTone::Primary => (accent, parse(colors.control_primary_ink()), None, None),
        ControlTone::Secondary => (surface, foreground, Some(border), None),
        ControlTone::Selected => (selection, foreground, None, Some(accent)),
        ControlTone::Quiet => (
            if state.hover || state.pressed {
                surface
            } else {
                Color::new(0., 0., 0., 0.)
            },
            foreground,
            None,
            None,
        ),
        ControlTone::Danger => (surface, foreground, Some(urgent), None),
    };
    let fill = if state.pressed {
        mix(
            base,
            if tone == ControlTone::Primary {
                ink
            } else {
                background
            },
            0.15,
        )
    } else if state.hover {
        mix(
            base,
            if tone == ControlTone::Primary {
                ink.contrasting_ink()
            } else {
                foreground
            },
            0.09,
        )
    } else {
        base
    };
    let ink = if tone == ControlTone::Primary && contrast(fill, ink) < 4.5 {
        fill.contrasting_ink()
    } else {
        ink
    };
    ControlAppearance {
        fill,
        ink,
        border,
        mark,
    }
}

fn mix(a: Color, b: Color, ratio: f32) -> Color {
    let blend = |x, y| x + (y - x) * ratio;
    Color::new(blend(a.r, b.r), blend(a.g, b.g), blend(a.b, b.b), a.a)
}

fn contrast(a: Color, b: Color) -> f32 {
    let luminance = |c: Color| {
        let linear = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Keyboard focus is offset from the control edge, not its selection indicator.
pub fn paint_focus(pixmap: &mut PixmapMut<'_>, bounds: Rect, colors: &PaletteColors) {
    if let Ok(accent) = Color::from_hex(&colors.accent) {
        stroke_rounded_rect(
            pixmap,
            Rect {
                x: bounds.x - 2.5,
                y: bounds.y - 2.5,
                width: bounds.width + 5.,
                height: bounds.height + 5.,
            },
            8.,
            accent,
        );
    }
}

/// Paint control chrome and return the appropriate ink for its content.
pub fn paint_control(
    pixmap: &mut PixmapMut<'_>,
    r: Rect,
    colors: &PaletteColors,
    tone: ControlTone,
    state: ControlState,
) -> Color {
    let style = resolve(colors, tone, state);
    if r.width > 0. && r.height > 0. {
        if style.fill.a > 0. {
            fill_rounded_rect(pixmap, r.x, r.y, r.width, r.height, 6., style.fill);
        }
        if let Some(border) = style.border.filter(|_| r.width > 1. && r.height > 1.) {
            stroke_rounded_rect(
                pixmap,
                Rect {
                    x: r.x + 0.5,
                    y: r.y + 0.5,
                    width: r.width - 1.,
                    height: r.height - 1.,
                },
                5.5,
                border,
            );
        }
        if let Some(mark) = style.mark.filter(|_| r.width > 16. && r.height > 6.) {
            fill_rounded_rect(
                pixmap,
                r.x + 8.,
                r.y + r.height - 3.,
                r.width - 16.,
                1.5,
                0.75,
                mark,
            );
        }
        if state.focus {
            paint_focus(pixmap, r, colors);
        }
    }
    style.ink
}

pub fn paint_button(
    pixmap: &mut PixmapMut<'_>,
    ctx: &mut RenderContext<'_>,
    bounds: Rect,
    label: &str,
    tone: ControlTone,
    state: ControlState,
) {
    let ink = paint_control(pixmap, bounds, &ctx.palette.colors, tone, state);
    let horizontal_padding = (bounds.width * 0.10).clamp(4., 8.);
    let width = (bounds.width - 2. * horizontal_padding).max(0.);
    if width == 0. {
        return;
    }
    let font = (ctx.palette.fonts.size as f32).min(bounds.height / 1.4);
    // Measure a single line so the final glyph never wraps below a compact button.
    let (natural_width, _) = ctx.text.measure_text(label, font, 2048.);
    let fit = ((width - 1.) / natural_width.max(1.)).clamp(0.5, 1.);
    let text_width = natural_width * fit;
    let font = font * fit;
    ctx.text.draw_text(
        pixmap,
        label,
        bounds.x + horizontal_padding + (width - text_width).max(0.) / 2.,
        bounds.y + (bounds.height - font * 1.3) / 2.,
        font,
        ink,
        width,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Palette;
    use tiny_skia::Pixmap;

    #[test]
    fn vexa_differentiates_actions_selection_and_focus_at_the_pixel_level() {
        let palette = Palette::default();
        let colors = &palette.colors;
        let normal = ControlState::default();
        let primary = resolve(colors, ControlTone::Primary, normal);
        let secondary = resolve(colors, ControlTone::Secondary, normal);
        let selected = resolve(colors, ControlTone::Selected, normal);
        assert_eq!(primary.fill.to_hex(), "#6adefa");
        assert_eq!(primary.ink.to_hex(), "#0b152b");
        assert!(contrast(primary.fill, primary.ink) >= 4.5);
        assert_eq!(secondary.fill.to_hex(), "#1d2a42");
        assert_eq!(secondary.border.unwrap().to_hex(), "#6a809e");
        assert_eq!(selected.fill.to_hex(), "#274a63");
        assert_eq!(selected.mark.unwrap().to_hex(), "#6adefa");
        let hover = resolve(
            colors,
            ControlTone::Secondary,
            ControlState {
                hover: true,
                ..normal
            },
        );
        let pressed = resolve(
            colors,
            ControlTone::Secondary,
            ControlState {
                pressed: true,
                ..normal
            },
        );
        assert_ne!(hover.fill, secondary.fill);
        assert_ne!(hover.fill, pressed.fill);

        let mut pixmap = Pixmap::new(140, 50).unwrap();
        let bounds = Rect {
            x: 10.,
            y: 10.,
            width: 120.,
            height: 30.,
        };
        paint_control(
            &mut pixmap.as_mut(),
            bounds,
            colors,
            ControlTone::Selected,
            ControlState {
                focus: true,
                ..normal
            },
        );
        assert_eq!(pixmap.pixel(70, 23).unwrap().demultiply().green(), 74);
        assert_eq!(pixmap.pixel(70, 37).unwrap().demultiply().green(), 222);
        assert_eq!(pixmap.pixel(70, 8).unwrap().alpha(), 0);
        assert!(pixmap.pixel(70, 7).unwrap().alpha() > 0);
    }
}

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ColorError {
    #[error("invalid hex color string: {0}")]
    InvalidHex(String),
}

/// RGBA color with f32 components in the range 0.0–1.0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Choose black or white ink by WCAG relative luminance.
    pub fn contrasting_ink(&self) -> Self {
        let linear = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let luma = 0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b);
        let ink = if luma > 0.179 { 0.0 } else { 1.0 };
        Self::new(ink, ink, ink, 1.0)
    }

    /// Parse a hex color string: `#rrggbb` or `#rrggbbaa`.
    pub fn from_hex(hex: &str) -> Result<Self, ColorError> {
        let hex = hex.strip_prefix('#').unwrap_or(hex);

        if !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(ColorError::InvalidHex(hex.into()));
        }
        match hex.len() {
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16)
                    .map_err(|_| ColorError::InvalidHex(format!("#{hex}")))?;
                let g = u8::from_str_radix(&hex[2..4], 16)
                    .map_err(|_| ColorError::InvalidHex(format!("#{hex}")))?;
                let b = u8::from_str_radix(&hex[4..6], 16)
                    .map_err(|_| ColorError::InvalidHex(format!("#{hex}")))?;
                Ok(Self {
                    r: r as f32 / 255.0,
                    g: g as f32 / 255.0,
                    b: b as f32 / 255.0,
                    a: 1.0,
                })
            }
            8 => {
                let r = u8::from_str_radix(&hex[0..2], 16)
                    .map_err(|_| ColorError::InvalidHex(format!("#{hex}")))?;
                let g = u8::from_str_radix(&hex[2..4], 16)
                    .map_err(|_| ColorError::InvalidHex(format!("#{hex}")))?;
                let b = u8::from_str_radix(&hex[4..6], 16)
                    .map_err(|_| ColorError::InvalidHex(format!("#{hex}")))?;
                let a = u8::from_str_radix(&hex[6..8], 16)
                    .map_err(|_| ColorError::InvalidHex(format!("#{hex}")))?;
                Ok(Self {
                    r: r as f32 / 255.0,
                    g: g as f32 / 255.0,
                    b: b as f32 / 255.0,
                    a: a as f32 / 255.0,
                })
            }
            _ => Err(ColorError::InvalidHex(format!("#{hex}"))),
        }
    }

    /// Parse Hyprland's `rgba(rrggbbaa)` format.
    pub fn from_hypr_rgba(s: &str) -> Result<Self, ColorError> {
        let s = s.trim();
        let inner = s
            .strip_prefix("rgba(")
            .and_then(|t| t.strip_suffix(')'))
            .ok_or_else(|| ColorError::InvalidHex(s.to_string()))?;
        Self::from_hex(inner)
    }

    /// Convert to Hyprland's `rgba(rrggbbaa)` format (always 8 hex digits).
    pub fn to_hypr_rgba(&self) -> String {
        let r = (self.r * 255.0).round() as u8;
        let g = (self.g * 255.0).round() as u8;
        let b = (self.b * 255.0).round() as u8;
        let a = (self.a * 255.0).round() as u8;
        format!("rgba({r:02x}{g:02x}{b:02x}{a:02x})")
    }

    /// Convert to `#rrggbb` (opaque) or `#rrggbbaa` hex string.
    pub fn to_hex(&self) -> String {
        let r = (self.r * 255.0).round() as u8;
        let g = (self.g * 255.0).round() as u8;
        let b = (self.b * 255.0).round() as u8;
        let a = (self.a * 255.0).round() as u8;

        if a == 255 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        }
    }

    /// Convert to a `tiny_skia::Color`.
    pub fn to_skia(&self) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba(self.r, self.g, self.b, self.a)
            .unwrap_or(tiny_skia::Color::BLACK)
    }

    /// Convert to HSV: `(hue 0..360, saturation 0..1, value 0..1)`.
    pub fn to_hsv(&self) -> (f32, f32, f32) {
        let r = self.r;
        let g = self.g;
        let b = self.b;

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;

        let v = max;
        let s = if max > 1e-6 { delta / max } else { 0.0 };
        let h = if delta < 1e-6 {
            0.0
        } else if max == r {
            60.0 * ((g - b) / delta).rem_euclid(6.0)
        } else if max == g {
            60.0 * ((b - r) / delta + 2.0)
        } else {
            60.0 * ((r - g) / delta + 4.0)
        };

        (h, s, v)
    }

    /// Create a color from HSV components plus alpha.
    /// `h` is in 0..360, `s` and `v` are in 0..1, `a` is in 0..1.
    pub fn from_hsv(h: f32, s: f32, v: f32, a: f32) -> Self {
        let c = v * s;
        let h_norm = h / 60.0;
        let x = c * (1.0 - (h_norm % 2.0 - 1.0).abs());
        let m = v - c;

        let (r1, g1, b1) = match h_norm as u32 {
            0 => (c, x, 0.0_f32),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };

        Self::new(
            (r1 + m).clamp(0.0, 1.0),
            (g1 + m).clamp(0.0, 1.0),
            (b1 + m).clamp(0.0, 1.0),
            a.clamp(0.0, 1.0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_rgb() {
        let hex = "#89b4fa";
        let color = Color::from_hex(hex).unwrap();
        assert_eq!(color.to_hex(), hex);
    }

    #[test]
    fn roundtrip_rgba() {
        let hex = "#1e1e2ed9";
        let color = Color::from_hex(hex).unwrap();
        assert_eq!(color.to_hex(), hex);
    }

    #[test]
    fn invalid_hex() {
        assert!(Color::from_hex("#zz0000").is_err());
        assert!(Color::from_hex("#123").is_err());
    }

    #[test]
    fn hsv_roundtrip_red() {
        let c = Color::new(1.0, 0.0, 0.0, 1.0);
        let (h, s, v) = c.to_hsv();
        assert!((h - 0.0).abs() < 0.1);
        assert!((s - 1.0).abs() < 0.01);
        assert!((v - 1.0).abs() < 0.01);
        let back = Color::from_hsv(h, s, v, 1.0);
        assert!((back.r - c.r).abs() < 0.01);
    }

    #[test]
    fn hsv_roundtrip_from_hex_red() {
        let orig = Color::from_hex("#ff0000").unwrap();
        let (h, s, v) = orig.to_hsv();
        assert!(h.abs() < 0.5, "hue should be ~0, got {h}");
        assert!((s - 1.0).abs() < 0.01);
        assert!((v - 1.0).abs() < 0.01);
        let back = Color::from_hsv(h, s, v, 1.0);
        assert!((back.r - 1.0).abs() < 0.01);
        assert!(back.g.abs() < 0.01);
        assert!(back.b.abs() < 0.01);
    }

    #[test]
    fn hsv_from_produces_correct_rgb() {
        let g = Color::from_hsv(120.0, 1.0, 1.0, 1.0);
        assert!((g.r).abs() < 0.01);
        assert!((g.g - 1.0).abs() < 0.01);
        assert!((g.b).abs() < 0.01);
    }

    #[test]
    fn hsv_white_and_black() {
        let white = Color::from_hsv(0.0, 0.0, 1.0, 1.0);
        assert!((white.r - 1.0).abs() < 0.01);
        assert!((white.g - 1.0).abs() < 0.01);
        assert!((white.b - 1.0).abs() < 0.01);

        let black = Color::from_hsv(0.0, 0.0, 0.0, 1.0);
        assert!(black.r.abs() < 0.01);
        assert!(black.g.abs() < 0.01);
        assert!(black.b.abs() < 0.01);
    }

    #[test]
    fn hsv_accent_blue_roundtrip() {
        let orig = Color::from_hex("#89b4fa").unwrap();
        let (h, s, v) = orig.to_hsv();
        let back = Color::from_hsv(h, s, v, 1.0);
        let tolerance = 1.0 / 255.0;
        assert!(
            (back.r - orig.r).abs() <= tolerance,
            "r off: {} vs {}",
            back.r,
            orig.r
        );
        assert!(
            (back.g - orig.g).abs() <= tolerance,
            "g off: {} vs {}",
            back.g,
            orig.g
        );
        assert!(
            (back.b - orig.b).abs() <= tolerance,
            "b off: {} vs {}",
            back.b,
            orig.b
        );
    }

    #[test]
    fn hypr_rgba_roundtrip() {
        let c = Color::from_hex("#89b4faee").unwrap();
        let hypr = c.to_hypr_rgba();
        assert_eq!(hypr, "rgba(89b4faee)");
        let back = Color::from_hypr_rgba(&hypr).unwrap();
        assert!((back.r - c.r).abs() < 0.001);
        assert!((back.g - c.g).abs() < 0.001);
        assert!((back.b - c.b).abs() < 0.001);
        assert!((back.a - c.a).abs() < 0.001);
    }

    #[test]
    fn hypr_rgba_opaque() {
        let c = Color::new(1.0, 0.0, 0.0, 1.0);
        assert_eq!(c.to_hypr_rgba(), "rgba(ff0000ff)");
    }

    #[test]
    fn hypr_rgba_invalid() {
        assert!(Color::from_hypr_rgba("notvalid").is_err());
        assert!(Color::from_hypr_rgba("rgb(ff0000)").is_err());
    }
}

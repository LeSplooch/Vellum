//! sRGB / linear color conversions, HSL manipulation, WCAG 2.1 contrast helpers,
//! and the canonical cross-crate `ColorScheme`.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Canonical OS / theme color-scheme preference shared across `vellum-core`,
/// `vellum-theme`, `vellum-platform`, and `vellum-app`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ColorScheme {
    #[default]
    Dark,
    Light,
    HighContrast,
}

impl ColorScheme {
    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark | Self::HighContrast)
    }

    pub const fn is_light(self) -> bool {
        matches!(self, Self::Light)
    }

    pub const fn is_high_contrast(self) -> bool {
        matches!(self, Self::HighContrast)
    }
}

/// Error returned when parsing a CSS-style hex color string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorParseError {
    pub input: String,
    pub reason: &'static str,
}

impl fmt::Display for ColorParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid hex color {:?}: {}", self.input, self.reason)
    }
}

impl std::error::Error for ColorParseError {}

/// sRGB color with normalized floating-point channels in `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Default for Color {
    fn default() -> Self {
        Self::TRANSPARENT
    }
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0.0, 0.0, 0.0, 0.0);
    pub const WHITE: Self = Self::rgba(1.0, 1.0, 1.0, 1.0);
    pub const BLACK: Self = Self::rgba(0.0, 0.0, 0.0, 1.0);

    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    /// Constructs an opaque sRGB color from 8-bit `r, g, b` channels.
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: 1.0,
        }
    }

    /// Constructs an sRGB color from 8-bit `r, g, b, a` channels.
    pub const fn from_rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    /// Constructs an opaque color from a packed `0xRRGGBB` integer.
    pub const fn from_u32(hex: u32) -> Self {
        let r = ((hex >> 16) & 0xFF) as u8;
        let g = ((hex >> 8) & 0xFF) as u8;
        let b = (hex & 0xFF) as u8;
        Self::from_rgb(r, g, b)
    }

    /// Constructs a color from a packed `0xRRGGBBAA` integer.
    pub const fn from_u32_rgba(hex: u32) -> Self {
        let r = ((hex >> 24) & 0xFF) as u8;
        let g = ((hex >> 16) & 0xFF) as u8;
        let b = ((hex >> 8) & 0xFF) as u8;
        let a = (hex & 0xFF) as u8;
        Self::from_rgba(r, g, b, a)
    }

    /// Constructs an opaque color from a `0xRRGGBB` hex literal.
    pub const fn from_hex(hex: u32) -> Self {
        Self::from_u32(hex)
    }

    /// Constructs a color from a `0xRRGGBB` hex literal and explicit alpha in `[0.0, 1.0]`.
    pub const fn from_hex_a(hex: u32, a: f32) -> Self {
        let c = Self::from_u32(hex);
        Self {
            r: c.r,
            g: c.g,
            b: c.b,
            a,
        }
    }

    /// Parses CSS hex notation: `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA` (leading `#` optional).
    pub fn parse_hex(input: &str) -> Result<Self, ColorParseError> {
        let raw = input.trim().strip_prefix('#').unwrap_or(input.trim());
        let bytes = raw.as_bytes();
        let hex_nibble = |b: u8| -> Option<u8> {
            match b {
                b'0'..=b'9' => Some(b - b'0'),
                b'a'..=b'f' => Some(b - b'a' + 10),
                b'A'..=b'F' => Some(b - b'A' + 10),
                _ => None,
            }
        };
        let hex_byte = |hi: u8, lo: u8| -> Option<u8> { Some((hex_nibble(hi)? << 4) | hex_nibble(lo)?) };
        let err = |reason| ColorParseError {
            input: input.to_string(),
            reason,
        };

        match bytes.len() {
            3 => {
                let r = hex_nibble(bytes[0]).ok_or_else(|| err("invalid hex digit"))?;
                let g = hex_nibble(bytes[1]).ok_or_else(|| err("invalid hex digit"))?;
                let b = hex_nibble(bytes[2]).ok_or_else(|| err("invalid hex digit"))?;
                Ok(Self::from_rgb(r * 17, g * 17, b * 17))
            }
            4 => {
                let r = hex_nibble(bytes[0]).ok_or_else(|| err("invalid hex digit"))?;
                let g = hex_nibble(bytes[1]).ok_or_else(|| err("invalid hex digit"))?;
                let b = hex_nibble(bytes[2]).ok_or_else(|| err("invalid hex digit"))?;
                let a = hex_nibble(bytes[3]).ok_or_else(|| err("invalid hex digit"))?;
                Ok(Self::from_rgba(r * 17, g * 17, b * 17, a * 17))
            }
            6 => {
                let r = hex_byte(bytes[0], bytes[1]).ok_or_else(|| err("invalid hex digit"))?;
                let g = hex_byte(bytes[2], bytes[3]).ok_or_else(|| err("invalid hex digit"))?;
                let b = hex_byte(bytes[4], bytes[5]).ok_or_else(|| err("invalid hex digit"))?;
                Ok(Self::from_rgb(r, g, b))
            }
            8 => {
                let r = hex_byte(bytes[0], bytes[1]).ok_or_else(|| err("invalid hex digit"))?;
                let g = hex_byte(bytes[2], bytes[3]).ok_or_else(|| err("invalid hex digit"))?;
                let b = hex_byte(bytes[4], bytes[5]).ok_or_else(|| err("invalid hex digit"))?;
                let a = hex_byte(bytes[6], bytes[7]).ok_or_else(|| err("invalid hex digit"))?;
                Ok(Self::from_rgba(r, g, b, a))
            }
            _ => Err(err("expected 3, 4, 6, or 8 hex digits")),
        }
    }

    pub fn to_rgba8(self) -> [u8; 4] {
        [
            (self.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.b.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.a.clamp(0.0, 1.0) * 255.0).round() as u8,
        ]
    }

    /// Formats as `#RRGGBB` when fully opaque, or `#RRGGBBAA` when translucent.
    pub fn to_hex(self) -> String {
        let [r, g, b, a] = self.to_rgba8();
        if a == 255 {
            format!("#{r:02X}{g:02X}{b:02X}")
        } else {
            format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
        }
    }

    /// Formats always as `#RRGGBB`, discarding alpha.
    pub fn to_hex_rgb(self) -> String {
        let [r, g, b, _] = self.to_rgba8();
        format!("#{r:02X}{g:02X}{b:02X}")
    }

    /// Formats always as `#RRGGBBAA`.
    pub fn to_hex_rgba(self) -> String {
        let [r, g, b, a] = self.to_rgba8();
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }

    pub const fn with_alpha(self, a: f32) -> Self {
        Self {
            r: self.r,
            g: self.g,
            b: self.b,
            a,
        }
    }

    pub fn mul_alpha(self, factor: f32) -> Self {
        self.with_alpha((self.a * factor).clamp(0.0, 1.0))
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        if t <= 0.0 {
            return self;
        }
        if t >= 1.0 {
            return other;
        }
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }

    pub const fn to_srgba(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }

    /// Premultiplied sRGB `[r*a, g*a, b*a, a]`.
    pub fn to_premultiplied(self) -> [f32; 4] {
        let a = self.a.clamp(0.0, 1.0);
        [
            self.r.clamp(0.0, 1.0) * a,
            self.g.clamp(0.0, 1.0) * a,
            self.b.clamp(0.0, 1.0) * a,
            a,
        ]
    }

    #[inline]
    pub fn srgb_to_linear_channel(c: f32) -> f32 {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    #[inline]
    pub fn linear_to_srgb_channel(c: f32) -> f32 {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        }
    }

    /// Converts sRGB channels into linear space suitable for sRGB GPU swapchains.
    pub fn to_linear(self) -> [f32; 4] {
        [
            Self::srgb_to_linear_channel(self.r),
            Self::srgb_to_linear_channel(self.g),
            Self::srgb_to_linear_channel(self.b),
            self.a.clamp(0.0, 1.0),
        ]
    }

    /// Premultiplied linear RGBA `[r_lin*a, g_lin*a, b_lin*a, a]`.
    pub fn to_premultiplied_linear(self) -> [f32; 4] {
        let [r, g, b, a] = self.to_linear();
        [r * a, g * a, b * a, a]
    }

    /// Converts linear RGBA channels back into sRGB.
    pub fn from_linear(linear: [f32; 4]) -> Self {
        Self {
            r: Self::linear_to_srgb_channel(linear[0]),
            g: Self::linear_to_srgb_channel(linear[1]),
            b: Self::linear_to_srgb_channel(linear[2]),
            a: linear[3].clamp(0.0, 1.0),
        }
    }

    /// Converts sRGB channels to `(hue_deg, saturation, lightness)` where
    /// `hue_deg` is in `[0.0, 360.0)` and `saturation`, `lightness` are in `[0.0, 1.0]`.
    pub fn to_hsl(self) -> (f32, f32, f32) {
        let r = self.r.clamp(0.0, 1.0);
        let g = self.g.clamp(0.0, 1.0);
        let b = self.b.clamp(0.0, 1.0);

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) * 0.5;
        let d = max - min;

        if d <= 1e-6 {
            return (0.0, 0.0, l);
        }

        let s = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };

        let mut h = if (max - r).abs() <= 1e-6 {
            ((g - b) / d) + if g < b { 6.0 } else { 0.0 }
        } else if (max - g).abs() <= 1e-6 {
            ((b - r) / d) + 2.0
        } else {
            ((r - g) / d) + 4.0
        };
        h *= 60.0;
        h = h.rem_euclid(360.0);

        (h, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
    }

    /// Constructs a color from `(hue_deg, saturation, lightness, alpha)`.
    pub fn from_hsl(h_deg: f32, s: f32, l: f32, a: f32) -> Self {
        let h = h_deg.rem_euclid(360.0) / 360.0;
        let s = s.clamp(0.0, 1.0);
        let l = l.clamp(0.0, 1.0);
        let a = a.clamp(0.0, 1.0);

        if s <= 1e-6 {
            return Self::rgba(l, l, l, a);
        }

        let q = if l < 0.5 {
            l * (1.0 + s)
        } else {
            l + s - l * s
        };
        let p = 2.0 * l - q;

        let hue_to_rgb = |t: f32| -> f32 {
            let t = t.rem_euclid(1.0);
            if t < 1.0 / 6.0 {
                p + (q - p) * 6.0 * t
            } else if t < 0.5 {
                q
            } else if t < 2.0 / 3.0 {
                p + (q - p) * (2.0 / 3.0 - t) * 6.0
            } else {
                p
            }
        };

        Self::rgba(
            hue_to_rgb(h + 1.0 / 3.0),
            hue_to_rgb(h),
            hue_to_rgb(h - 1.0 / 3.0),
            a,
        )
    }

    /// Converts sRGB channels to `(hue_deg, saturation, value)` in HSV space where
    /// `hue_deg` is in `[0.0, 360.0)` and `saturation`, `value` are in `[0.0, 1.0]`.
    pub fn to_hsv(self) -> (f32, f32, f32) {
        let r = self.r.clamp(0.0, 1.0);
        let g = self.g.clamp(0.0, 1.0);
        let b = self.b.clamp(0.0, 1.0);

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let v = max;
        let s = if max <= 1e-6 { 0.0 } else { d / max };

        let h = if d <= 1e-6 {
            0.0
        } else if (max - r).abs() <= 1e-6 {
            60.0 * (((g - b) / d).rem_euclid(6.0))
        } else if (max - g).abs() <= 1e-6 {
            60.0 * (((b - r) / d) + 2.0)
        } else {
            60.0 * (((r - g) / d) + 4.0)
        };

        (h.rem_euclid(360.0), s.clamp(0.0, 1.0), v.clamp(0.0, 1.0))
    }

    /// Constructs a color from HSV `(hue_deg, saturation, value)` and `alpha`.
    pub fn from_hsv(h_deg: f32, s: f32, v: f32, a: f32) -> Self {
        let h = h_deg.rem_euclid(360.0);
        let s = s.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);
        let a = a.clamp(0.0, 1.0);

        if s <= 1e-6 {
            return Self::rgba(v, v, v, a);
        }

        let c = v * s;
        let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
        let m = v - c;
        let (r1, g1, b1) = if h < 60.0 {
            (c, x, 0.0)
        } else if h < 120.0 {
            (x, c, 0.0)
        } else if h < 180.0 {
            (0.0, c, x)
        } else if h < 240.0 {
            (0.0, x, c)
        } else if h < 300.0 {
            (x, 0.0, c)
        } else {
            (c, 0.0, x)
        };

        Self::rgba(r1 + m, g1 + m, b1 + m, a)
    }

    /// Increases HSL lightness by `amount` (clamped to `[0.0, 1.0]`).
    pub fn lighten(self, amount: f32) -> Self {
        let (h, s, l) = self.to_hsl();
        Self::from_hsl(h, s, (l + amount).clamp(0.0, 1.0), self.a)
    }

    /// Decreases HSL lightness by `amount` (clamped to `[0.0, 1.0]`).
    pub fn darken(self, amount: f32) -> Self {
        let (h, s, l) = self.to_hsl();
        Self::from_hsl(h, s, (l - amount).clamp(0.0, 1.0), self.a)
    }

    /// Porter-Duff source-over composite of `self` over `backdrop` in sRGB space.
    pub fn composite_over(self, backdrop: Self) -> Self {
        let sa = self.a.clamp(0.0, 1.0);
        let da = backdrop.a.clamp(0.0, 1.0);
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 1e-6 {
            return Self::TRANSPARENT;
        }
        Self::rgba(
            (self.r * sa + backdrop.r * da * (1.0 - sa)) / out_a,
            (self.g * sa + backdrop.g * da * (1.0 - sa)) / out_a,
            (self.b * sa + backdrop.b * da * (1.0 - sa)) / out_a,
            out_a,
        )
    }

    /// WCAG 2.1 relative luminance in `[0.0, 1.0]`.
    pub fn relative_luminance(self) -> f32 {
        let [r, g, b, _] = self.to_linear();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// WCAG 2.1 contrast ratio in `[1.0, 21.0]`.
    pub fn contrast_ratio(self, other: Self) -> f32 {
        let l1 = self.relative_luminance();
        let l2 = other.relative_luminance();
        let (lighter, darker) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (lighter + 0.05) / (darker + 0.05)
    }

    /// WCAG 2.1 AA normal-text compliance (`>= 4.5:1`).
    pub fn meets_wcag_aa(self, background: Self) -> bool {
        self.contrast_ratio(background) >= 4.5
    }

    /// WCAG 2.1 AA large-text / UI component compliance (`>= 3.0:1`).
    pub fn meets_wcag_aa_large(self, background: Self) -> bool {
        self.contrast_ratio(background) >= 3.0
    }

    /// WCAG 2.1 AAA normal-text compliance (`>= 7.0:1`).
    pub fn meets_wcag_aaa(self, background: Self) -> bool {
        self.contrast_ratio(background) >= 7.0
    }

    /// WCAG 2.1 AAA large-text compliance (`>= 4.5:1`).
    pub fn meets_wcag_aaa_large(self, background: Self) -> bool {
        self.contrast_ratio(background) >= 4.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_conversions_and_parsing() {
        let c = Color::from_hex(0xFFD07D);
        assert_eq!(c.to_rgba8(), [0xFF, 0xD0, 0x7D, 0xFF]);
        assert_eq!(c.to_hex(), "#FFD07D");
        assert_eq!(Color::parse_hex("#ffd07d").unwrap(), c);
        assert_eq!(Color::parse_hex("FFD07D").unwrap(), c);

        let short = Color::parse_hex("#f0a").unwrap();
        assert_eq!(short.to_rgba8(), [0xFF, 0x00, 0xAA, 0xFF]);

        let alpha = Color::parse_hex("#12345680").unwrap();
        assert_eq!(alpha.to_rgba8(), [0x12, 0x34, 0x56, 0x80]);
        assert_eq!(alpha.to_hex(), "#12345680");
        assert_eq!(Color::from_u32_rgba(0x12345680), alpha);

        assert!(Color::parse_hex("#12345").is_err());
        assert!(Color::parse_hex("#GGGGGG").is_err());
    }

    #[test]
    fn linear_premultiplied_and_hsl_roundtrip() {
        let gold = Color::from_hex(0xFFD07D);
        let lin = gold.to_linear();
        let back = Color::from_linear(lin);
        assert!((gold.r - back.r).abs() < 1e-4);
        assert!((gold.g - back.g).abs() < 1e-4);
        assert!((gold.b - back.b).abs() < 1e-4);

        let semi = gold.with_alpha(0.5);
        assert_eq!(semi.mul_alpha(0.5).a, 0.25);
        let premul = semi.to_premultiplied();
        assert!((premul[0] - gold.r * 0.5).abs() < 1e-5);
        assert!((premul[3] - 0.5).abs() < 1e-5);

        let (h, s, l) = gold.to_hsl();
        let hsl_back = Color::from_hsl(h, s, l, 1.0);
        assert!((gold.r - hsl_back.r).abs() < 1e-4);
        assert!((gold.g - hsl_back.g).abs() < 1e-4);
        assert!((gold.b - hsl_back.b).abs() < 1e-4);

        for sample in [
            gold,
            Color::from_hex(0xE0303C),
            Color::from_hex(0x14C8E0),
            Color::from_hex(0x9B4DFF),
            Color::from_hex(0x2FD08C),
            Color::BLACK,
            Color::WHITE,
            Color::from_hex(0x7F7F7F),
        ] {
            let (hv, sv, vv) = sample.to_hsv();
            let hsv_back = Color::from_hsv(hv, sv, vv, 0.75);
            assert!((sample.r - hsv_back.r).abs() < 1e-4);
            assert!((sample.g - hsv_back.g).abs() < 1e-4);
            assert!((sample.b - hsv_back.b).abs() < 1e-4);
            assert!((hsv_back.a - 0.75).abs() < 1e-5);
        }

        let lighter = Color::from_hex(0x221C38).lighten(0.15);
        let darker = Color::from_hex(0xFFD07D).darken(0.15);
        assert!(lighter.relative_luminance() > Color::from_hex(0x221C38).relative_luminance());
        assert!(darker.relative_luminance() < gold.relative_luminance());
    }

    #[test]
    fn wcag_luminance_and_contrast() {
        assert!((Color::BLACK.relative_luminance() - 0.0).abs() < 1e-6);
        assert!((Color::WHITE.relative_luminance() - 1.0).abs() < 1e-6);
        assert!((Color::WHITE.contrast_ratio(Color::BLACK) - 21.0).abs() < 1e-3);
        assert!(Color::WHITE.meets_wcag_aa(Color::BLACK));
        assert!(Color::WHITE.meets_wcag_aaa(Color::BLACK));
        assert!(!Color::from_hex(0x777777).meets_wcag_aa(Color::from_hex(0x888888)));
    }

    #[test]
    fn color_scheme_default_and_serde() {
        assert_eq!(ColorScheme::default(), ColorScheme::Dark);
        assert!(ColorScheme::Dark.is_dark());
        assert!(ColorScheme::Light.is_light());
        assert!(ColorScheme::HighContrast.is_high_contrast());

        let json = serde_json::to_string(&ColorScheme::HighContrast).unwrap();
        let round: ColorScheme = serde_json::from_str(&json).unwrap();
        assert_eq!(round, ColorScheme::HighContrast);
    }
}

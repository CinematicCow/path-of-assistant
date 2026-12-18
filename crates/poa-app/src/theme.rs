//! Palette, typography, metrics and bundled fonts ported from the original Next.js UI.

use rune::{Color, Family, TextStyle};

/// Bundled faces: Inter (body), Cinzel (display), JetBrains Mono (code), with italics.
pub static FONTS: &[&[u8]] = &[
    include_bytes!("../../../assets/fonts/Inter.ttf"),
    include_bytes!("../../../assets/fonts/Inter-Italic.ttf"),
    include_bytes!("../../../assets/fonts/Cinzel.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-Italic.ttf"),
];

/// The sans slot lists Cinzel after Inter so display text has a fallback; mono is JetBrains Mono.
pub const FAMILIES: (&str, &str) = ("Inter, Cinzel", "JetBrains Mono");

/// Main window size in points.
pub const WINDOW: (f32, f32) = (1180.0, 820.0);
/// Smallest supported window in points.
pub const MIN_WINDOW: (f32, f32) = (960.0, 640.0);
/// Left environments sidebar width in points (Tailwind `w-60`).
pub const SIDEBAR_W: f32 = 240.0;
/// Chat pane width in points with the build stage open.
pub const CHAT_W: f32 = 420.0;
/// Resize handle width in points.
pub const RESIZE_W: f32 = 6.0;

/// Builds a color from a 24-bit RGB literal such as `0x060506`.
const fn rgb(hex: u32) -> Color {
    assert!(hex <= 0xff_ffff, "rgb literal must fit 24 bits");
    Color {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

/// `color` at opacity `alpha`, clamped to `0.0..=1.0`.
const fn fade(color: Color, alpha: f32) -> Color {
    assert!(alpha >= 0.0, "alpha must not be negative");
    assert!(alpha <= 1.0, "alpha must not exceed one");
    Color {
        r: color.r,
        g: color.g,
        b: color.b,
        a: alpha,
    }
}

/// Semantic colors used by every view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub page: Color,
    pub sidebar: Color,
    pub panel: Color,
    pub panel_alt: Color,
    pub panel_deep: Color,
    pub chat: Color,
    pub border: Color,
    pub border_strong: Color,
    pub border_accent: Color,
    pub text: Color,
    pub text_bright: Color,
    pub text_muted: Color,
    pub gold: Color,
    pub gold_bright: Color,
    pub crimson: Color,
    pub crimson_deep: Color,
    pub crimson_soft: Color,
    pub selection: Color,
    pub active: Color,
    pub focus: Color,
    pub danger: Color,
    pub warning: Color,
    pub success: Color,
    pub shadow: Color,
}

const DARK: Theme = Theme {
    page: rgb(0x060506),
    sidebar: rgb(0x0d0809),
    panel: rgb(0x110809),
    panel_alt: rgb(0x190e10),
    panel_deep: rgb(0x0c0709),
    chat: rgb(0x0f090a),
    border: rgb(0x2a1618),
    border_strong: rgb(0x3a1e20),
    border_accent: rgb(0x4f2428),
    text: rgb(0xe6dfd7),
    text_bright: rgb(0xf3e9dc),
    text_muted: rgb(0x9c8985),
    gold: rgb(0xdfba78),
    gold_bright: rgb(0xe8cf9b),
    crimson: rgb(0xb83737),
    crimson_deep: rgb(0x922828),
    crimson_soft: rgb(0x8f2626),
    selection: fade(rgb(0x9a2c2c), 0.4),
    active: rgb(0x220e11),
    focus: rgb(0xdfba78),
    danger: rgb(0xe05252),
    warning: rgb(0xc89b54),
    success: rgb(0x7fae7a),
    shadow: fade(rgb(0x000000), 0.55),
};

/// The one dark theme of the original app.
pub const fn theme() -> &'static Theme {
    &DARK
}

/// Display heading style (Cinzel).
pub fn display(size: f32, weight: f32) -> TextStyle {
    assert!(size > 0.0, "font size must be positive");
    assert!(
        (100.0..=900.0).contains(&weight),
        "font weight is out of range"
    );
    TextStyle::new(size, weight).family(Family::Named("Cinzel"))
}

/// Body style (Inter through the sans slot).
pub fn body(size: f32, weight: f32) -> TextStyle {
    assert!(size > 0.0, "font size must be positive");
    assert!(
        (100.0..=900.0).contains(&weight),
        "font weight is out of range"
    );
    TextStyle::new(size, weight)
}

/// Code style (JetBrains Mono through the mono slot).
pub fn mono(size: f32, weight: f32) -> TextStyle {
    assert!(size > 0.0, "font size must be positive");
    assert!(
        (100.0..=900.0).contains(&weight),
        "font weight is out of range"
    );
    TextStyle::new(size, weight).family(Family::Mono)
}

/// Turkish glyph sample used by snapshots and tests.
pub const TURKISH_SAMPLE: &str = "Türkçe: İ, ı, ş, ğ, ç, ö, ü";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_are_present_and_look_like_ttf() {
        assert_eq!(FONTS.len(), 5);
        for font in FONTS {
            assert!(font.len() > 1024, "font file is too small");
            let magic = u32::from_be_bytes([font[0], font[1], font[2], font[3]]);
            let is_ttf = magic == 0x0001_0000 || magic == 0x7472_7565;
            let is_otf = magic == 0x4f54_544f;
            assert!(is_ttf || is_otf, "unknown font magic {magic:#x}");
        }
    }

    #[test]
    fn palette_matches_the_original_tokens() {
        let t = theme();
        assert_eq!(t.page, rgb(0x060506));
        assert_eq!(t.text, rgb(0xe6dfd7));
        assert_eq!(t.gold, rgb(0xdfba78));
        assert_eq!(t.selection.a, 0.4);
        assert!(
            t.sidebar.r < t.border.r,
            "sidebar is darker than its border"
        );
    }

    #[test]
    fn typography_uses_the_bundled_families() {
        assert_eq!(display(20.0, 600.0).family, Family::Named("Cinzel"));
        assert_eq!(body(13.0, 400.0).family, Family::Sans);
        assert_eq!(mono(11.0, 500.0).family, Family::Mono);
    }

    #[test]
    #[should_panic(expected = "font size must be positive")]
    fn typography_rejects_a_zero_size() {
        let _ = body(0.0, 400.0);
    }

    #[test]
    #[should_panic(expected = "font weight is out of range")]
    fn typography_rejects_an_oversized_weight() {
        let _ = display(12.0, 1000.0);
    }
}

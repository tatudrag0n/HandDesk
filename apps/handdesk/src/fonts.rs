//! Japanese font loading for egui.
//!
//! egui's bundled default fonts have no Japanese glyphs, so Japanese UI
//! text would render as tofu boxes. Instead of bundling a font file
//! (licensing), load a Japanese system font at runtime and register it
//! as a fallback in both font families. Latin text and emoji keep using
//! the defaults; only glyphs the defaults lack fall through to this font.
//! If no candidate exists, the app still runs with default fonts.

use std::sync::Arc;

/// Candidate Japanese system fonts, in preference order.
#[cfg(windows)]
const CANDIDATES: &[&str] = &[
    r"C:\Windows\Fonts\YuGothM.ttc",    // Yu Gothic Medium (Win10/11 standard)
    r"C:\Windows\Fonts\YuGothR.ttc",    // Yu Gothic Regular
    r"C:\Windows\Fonts\meiryo.ttc",     // Meiryo
    r"C:\Windows\Fonts\BIZ-UDGothicR.ttc",
    r"C:\Windows\Fonts\msgothic.ttc",   // MS Gothic (last resort, always present)
];

#[cfg(not(windows))]
const CANDIDATES: &[&str] = &[
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
];

/// Install a Japanese fallback font into the egui context, if found.
pub fn install_japanese_font(ctx: &egui::Context) {
    for path in CANDIDATES {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "japanese_system".to_owned(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        // Append as fallback: default fonts win for Latin/emoji, Japanese
        // glyphs resolve here instead of tofu.
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push("japanese_system".to_owned());
        }
        ctx.set_fonts(fonts);
        tracing::info!("Japanese UI font loaded from {path}");
        return;
    }
    tracing::warn!("No Japanese system font found; Japanese text may render as tofu");
}

//! Emojis: the ones Sqyre offers, the first of a name, and how they are
//! drawn (`fields.md`).

use std::sync::{Arc, LazyLock};

use egui::{FontFamily, FontId, GlyphBitmap, GlyphRasterizer, GlyphRasterizerRequest};
use epaint::text::{FontData, FontDefinitions, Fonts, TextOptions, ViewportKey};
use parking_lot::Mutex;
use unicode_segmentation::UnicodeSegmentation;

/// One emoji to pick.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Emoji {
    pub(crate) text: &'static str,
    /// What Unicode calls it.
    pub(crate) name: &'static str,
    /// The group Unicode puts it in.
    pub(crate) group: &'static str,
}

/// Every emoji in Unicode's order, but for those of one skin tone. The file
/// is Unicode's `emoji-test.txt`, cut to each emoji and its name under the
/// `# ` title of its group.
pub(crate) fn all() -> &'static [Emoji] {
    static ALL: LazyLock<Vec<Emoji>> = LazyLock::new(|| {
        let mut group = "";
        let mut emojis = Vec::new();
        for line in include_str!("../assets/emoji/emoji.txt").lines() {
            if let Some(title) = line.strip_prefix("# ") {
                group = title;
            } else if let Some((text, name)) = line.split_once(' ') {
                emojis.push(Emoji { text, name, group });
            }
        }
        emojis
    });
    &ALL
}

/// The first emoji in `text`, whole: a flag or a joined one is several
/// characters.
pub(crate) fn first_in(text: &str) -> Option<&str> {
    let mut clusters = text.graphemes(true);
    clusters.find(|cluster| egui::has_emoji_presentation(cluster))
}

/// The font's family, in the fonts that hold it alone.
const FONT: &str = "Noto Color Emoji";

fn emoji_fonts() -> Fonts {
    let mut definitions = FontDefinitions::empty();
    let font = FontData::from_static(include_bytes!("../assets/emoji/Noto-COLRv1.ttf"));
    definitions
        .font_data
        .insert(FONT.to_owned(), Arc::new(font));
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        definitions.families.insert(family, vec![FONT.to_owned()]);
    }
    Fonts::new(TextOptions::default(), definitions)
}

/// Draws every emoji in its own colours, whatever the text around it is set
/// in. A font in the text's own fallback chain could not: egui takes the
/// first font that has a character, so the symbols that are both text and
/// emoji, such as ⚠ and ❤, would always be one or the other.
pub(crate) fn rasterizer() -> GlyphRasterizer {
    let fonts = LazyLock::new(|| Mutex::new(emoji_fonts()));
    let draw = move |request: &GlyphRasterizerRequest<'_>| {
        if !egui::has_emoji_presentation(request.cluster) {
            return None;
        }
        rasterize(&mut fonts.lock(), request.cluster, request.font_size_px)
    };
    GlyphRasterizer::new("sqyre-emoji", draw).with_priority(egui::FontPriority::Highest)
}

/// `cluster` as the one coloured glyph that `fonts` has for it.
fn rasterize(fonts: &mut Fonts, cluster: &str, size: f32) -> Option<egui::RasterizedGlyph> {
    // Empties the atlas once it fills up.
    fonts.begin_pass(TextOptions::default(), ViewportKey::default());
    let font = FontId::new(size, FontFamily::Proportional);
    let galley = fonts.with_pixels_per_point(1.0).layout_no_wrap(
        cluster.to_owned(),
        font,
        egui::Color32::WHITE,
    );
    let row = galley.rows.first()?;
    let mut drawn = row
        .glyphs
        .iter()
        .filter(|glyph| !glyph.uv_rect.is_nothing());
    let glyph = drawn.next().filter(|glyph| glyph.is_color)?;
    if drawn.next().is_some() {
        return None;
    }
    let (min, max) = (glyph.uv_rect.min, glyph.uv_rect.max);
    let corner = min.map(usize::from);
    let extent = [0, 1].map(|axis| usize::from(max[axis] - min[axis]));
    Some(egui::RasterizedGlyph {
        bitmap: GlyphBitmap {
            image: fonts
                .texture_atlas()
                .image()
                .region_by_pixels(corner, extent),
            offset_px: glyph.uv_rect.offset,
            is_color: true,
        },
        advance_px: row.glyphs.iter().map(|glyph| glyph.advance_width).sum(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_emoji_offered_draws_as_one_coloured_glyph() {
        assert!(all().len() > 1800, "{}", all().len());
        let undrawn = |emojis: &'static [Emoji]| {
            let mut fonts = emoji_fonts();
            let mut drawn = move |emoji: &Emoji| {
                first_in(emoji.text) == Some(emoji.text)
                    && rasterize(&mut fonts, emoji.text, 8.0).is_some()
            };
            let emojis = emojis.iter();
            emojis.filter(|emoji| !drawn(emoji)).collect::<Vec<_>>()
        };
        // Side by side: a debug build takes its time over each.
        let missing = std::thread::scope(|scope| {
            let parts = all().chunks(all().len().div_ceil(4));
            let parts: Vec<_> = parts
                .map(|part| scope.spawn(move || undrawn(part)))
                .collect();
            let parts = parts.into_iter();
            parts
                .flat_map(|part| part.join().expect("no panic"))
                .collect::<Vec<_>>()
        });
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn the_first_emoji_of_a_name_is_whole() {
        for (name, first) in [
            ("Farm", None),
            ("", None),
            ("Route 66 #1", None),
            // Text by itself, an emoji where it asks to be one.
            ("I \u{2764} it", None),
            ("I \u{2764}\u{fe0f} it", Some("\u{2764}\u{fe0f}")),
            ("Farm 🌾 and 🐔", Some("🌾")),
            ("🇸🇪🇳🇴", Some("🇸🇪")),
            ("x👨\u{200d}👩\u{200d}👧y", Some("👨\u{200d}👩\u{200d}👧")),
        ] {
            assert_eq!(first_in(name), first, "{name:?}");
        }
    }
}

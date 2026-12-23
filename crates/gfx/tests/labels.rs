//! The pixel font's atlas and the layout of labels, without a GPU.

use gfx::labels::{GlyphAtlas, Label, PIXEL_FONT_HEIGHT, layout};

const CHARACTERS: &str = "0123456789,-";

fn label(x: f32, y: f32, text: &str) -> Label {
    Label {
        centre: [x, y],
        text: text.into(),
    }
}

/// The pixels of a character's glyph as rows of `#` and spaces.
fn drawn(atlas: &GlyphAtlas, character: char) -> Vec<String> {
    let glyph = atlas.glyph(character).unwrap();
    let [left, top, width, height] = glyph.rect;
    (top..top + height)
        .map(|y| {
            (left..left + width)
                .map(|x| match atlas.pixels[(y * atlas.size[0] + x) as usize] {
                    0 => ' ',
                    255 => '#',
                    other => panic!("coverage {other}"),
                })
                .collect()
        })
        .collect()
}

#[test]
fn every_character_has_a_glyph_of_the_font_height() {
    let atlas = GlyphAtlas::pixel_font();
    for c in CHARACTERS.chars() {
        let glyph = atlas.glyph(c).unwrap_or_else(|| panic!("{c:?}"));
        assert_eq!(glyph.rect[3], PIXEL_FONT_HEIGHT, "{c:?}");
    }
    assert!(atlas.glyph('x').is_none());
}

#[test]
fn digits_are_three_by_five_and_all_different() {
    let atlas = GlyphAtlas::pixel_font();
    assert_eq!(PIXEL_FONT_HEIGHT, 5);
    assert_eq!(drawn(&atlas, '8'), ["###", "# #", "###", "# #", "###"]);
    assert_eq!(drawn(&atlas, '1'), [" # ", "## ", " # ", " # ", "###"]);
    let mut digits: Vec<Vec<String>> = ('0'..='9').map(|c| drawn(&atlas, c)).collect();
    assert!(digits.iter().flatten().all(|row| row.len() == 3));
    digits.sort();
    digits.dedup();
    assert_eq!(digits.len(), 10);
}

#[test]
fn glyphs_do_not_overlap_in_the_atlas() {
    let atlas = GlyphAtlas::pixel_font();
    let rects: Vec<[u32; 4]> = CHARACTERS
        .chars()
        .map(|c| atlas.glyph(c).unwrap().rect)
        .collect();
    for (i, a) in rects.iter().enumerate() {
        for b in &rects[i + 1..] {
            let apart = a[0] + a[2] <= b[0]
                || b[0] + b[2] <= a[0]
                || a[1] + a[3] <= b[1]
                || b[1] + b[3] <= a[1];
            assert!(apart, "{a:?} {b:?}");
        }
    }
}

#[test]
fn a_label_is_centred_on_whole_pixels() {
    let atlas = GlyphAtlas::pixel_font();
    // 3 + 1 + 3 + 1 + 2 (the comma) + 1 + 3 = 14 pixels wide, 5 high.
    let quads = layout(&atlas, &label(100.0, 50.0, "12,7"));
    assert_eq!(quads.len(), 4);
    let corners: Vec<[f32; 2]> = quads.iter().map(|q| q.corner).collect();
    assert_eq!(
        corners,
        [[93.0, 47.0], [97.0, 47.0], [101.0, 47.0], [104.0, 47.0]]
    );
    assert_eq!(quads[0].size, [3.0, 5.0]);
    assert_eq!(quads[2].size, [2.0, 5.0]);
}

#[test]
fn unknown_characters_are_skipped() {
    let atlas = GlyphAtlas::pixel_font();
    assert_eq!(layout(&atlas, &label(0.0, 0.0, "1x2")).len(), 2);
}

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;

use super::atlas::{self, Atlas, Raster};
use super::glyph::{Line, Outline, placed, side, slot};
use super::desc::{ANSI_BYTES, Desc, FACE_UNITS, LOGFONT_BYTES, WIDE_BYTES, face_of, face_of_ansi};

/// 欄の名前は最初の 0 の前の多くても 31 単位で、後ろは 0。
fn terminated(face: &[u16; FACE_UNITS]) -> bool {
    let end = face.iter().position(|&unit| unit == 0);
    end.is_some_and(|end| face.iter().skip(end).all(|&unit| unit == 0))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn the_face_keeps_the_start_of_the_name(units in prop::collection::vec(any::<u16>(), 0..48)) {
        let face = face_of(&units);
        let kept = face.iter().take_while(|&&unit| unit != 0).count();
        let same = face.iter().zip(&units).take(kept).all(|(a, b)| a == b);
        prop_assert!(terminated(&face));
        prop_assert!(same);
    }

    #[test]
    fn an_ascii_name_is_widened_as_it_is(name in "[ -~]{0,48}") {
        let face = face_of_ansi(name.as_bytes(), CodePage::Western);
        let units: Vec<u16> = name.encode_utf16().collect();
        prop_assert_eq!(face, Some(face_of(&units)));
    }

    #[test]
    fn a_wide_description_is_written_as_it_was_read(bytes in prop::collection::vec(any::<u8>(), WIDE_BYTES)) {
        let bytes: [u8; WIDE_BYTES] = bytes.try_into().unwrap_or([0; WIDE_BYTES]);
        let desc = Desc::from_wide(&bytes);
        let written = desc.map(|desc| desc.wide_bytes());
        let head = written.as_ref().map(|written| written.iter().take(24).eq(bytes.iter().take(24)));
        let again = written.and_then(|written| written.first_chunk::<WIDE_BYTES>().and_then(Desc::from_wide));
        prop_assert_eq!(head, Some(true));
        prop_assert_eq!(again, desc);
    }

    #[test]
    fn an_ascii_description_survives_both_forms(head in prop::collection::vec(any::<u8>(), 24), name in "[ -~]{0,31}") {
        let mut bytes = head;
        bytes.extend_from_slice(name.as_bytes());
        bytes.resize(ANSI_BYTES, 0);
        let bytes: [u8; ANSI_BYTES] = bytes.try_into().unwrap_or([0; ANSI_BYTES]);
        let desc = Desc::from_ansi(&bytes, CodePage::Western);
        let written = desc.and_then(|desc| desc.ansi_bytes(CodePage::Western));
        prop_assert_eq!(written, Some(bytes.to_vec()));
    }

    #[test]
    fn the_logfont_carries_the_description(units in prop::collection::vec(1u16..0x80, 0..31), height in any::<u32>(), weight in any::<u32>()) {
        let desc = Desc { height, weight, face: face_of(&units), ..Desc::default() };
        let logfont = desc.logfont();
        let words: Vec<u32> = logfont.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        prop_assert_eq!(logfont.len(), LOGFONT_BYTES);
        prop_assert_eq!(words.first(), Some(&height));
        prop_assert_eq!(words.get(4), Some(&weight));
        let named = logfont.iter().skip(28).copied().eq(desc.face.iter().flat_map(|unit| unit.to_le_bytes()));
        prop_assert!(named);
    }

    #[test]
    fn slots_do_not_repeat(a in 0u32..4096, b in 0u32..4096) {
        let same = slot(a) == slot(b);
        prop_assert_eq!(same, a == b);
    }

    #[test]
    fn a_glyph_keeps_a_border_of_one_pixel(width in 1u16..64, height in 1u16..64, left in -8i16..8, top in -8i16..64, size in 8u16..64, index in 0u32..64) {
        let line = Line { height: size, ascent: size };
        let outline = Outline { width, height, left, top };
        let glyph = placed(outline, line, index);
        let kept = i32::from(width).saturating_add(i32::from(left.min(0)));
        prop_assert_eq!(glyph.size[0], kept.max(0).saturating_add(2));
        prop_assert!(glyph.cell[0] >= -1);
        prop_assert!(glyph.cell[1] >= 0);
        prop_assert!(side(line).is_power_of_two());
    }

    #[test]
    fn a_raster_stays_in_its_box(width in 1u16..16, height in 1u16..16, left in -3i16..4, top in 0i16..14, level in 1u8..) {
        let area = [i32::from(left), 0i32.saturating_sub(i32::from(top)), i32::from(left).saturating_add(i32::from(width)), i32::from(height).saturating_sub(i32::from(top))];
        let levels = vec![level; usize::from(width).saturating_mul(usize::from(height))];
        let raster = Raster { size: [width, height], origin: [left, top], line: [16, 14], area, levels };
        prop_assert!(raster.inked());
        let mut held = Atlas::default();
        prop_assert!(held.full(&raster));
        held.grow(7);
        let (texture, glyph) = held.place(1, &raster).ok_or_else(|| TestCaseError::fail("no place"))?;
        prop_assert_eq!(texture, 7);
        let low = glyph.at;
        let high = [low[0].saturating_add(glyph.size[0]), low[1].saturating_add(glyph.size[1])];
        for ([x, y], value) in atlas::texels(&raster, glyph) {
            prop_assert!(i64::from(x) > i64::from(low[0]) && i64::from(x) < i64::from(high[0]));
            prop_assert!(i64::from(y) >= i64::from(low[1]) && i64::from(y) < i64::from(high[1]));
            prop_assert_eq!(value & atlas::BLANK, atlas::BLANK);
        }
    }
}

#[test]
fn the_places_match_windows() {
    // guest/d3dxglyph.golden の MS Gothic 16 の 'A' と Verdana -20 の 'j'。
    let a = placed(Outline { width: 7, height: 13, left: 0, top: 13 }, Line { height: 16, ascent: 14 }, 0);
    assert_eq!((a.at, a.size, a.cell), ([3, 0], [9, 15], [-1, 0]));
    let j = placed(Outline { width: 6, height: 19, left: -1, top: 15 }, Line { height: 25, ascent: 21 }, 7);
    assert_eq!((j.at, j.size, j.cell), ([108, 40], [7, 21], [-1, 5]));
}

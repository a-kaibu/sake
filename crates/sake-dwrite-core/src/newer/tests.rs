use proptest::prelude::*;
use sake_font::sysface::FontFile;
use sake_winapi::args::{ComObject, Number};
use sake_winapi::guest::Va;

use super::calls::*;
use super::coverage::*;
use super::glyphs::*;
use sake_winapi::args::{Bool32, DataLength};
use super::*;
use crate::collections::tests::every_font;
use crate::faces::calls::tests::{Held, OUT, glyphs, memory, read};

/// 機械のフォント `name` のファイル。
pub(crate) fn file(name: &str) -> FontFile {
    let bytes = sake_testkit::machine_font(name).unwrap();
    FontFile { machine: Some(name.to_owned()), ..FontFile::parse(&bytes).unwrap() }
}

/// ファイル `name` の書体に、模倣 `added` を足して持つ表。
pub(crate) fn showing(name: &str, added: u32) -> Held {
    let row = every_font().into_iter().find(|row| row.simulations == 0 && row.path.to_ascii_lowercase().ends_with(name)).unwrap();
    Held(Look { row, added })
}

/// Windows 実機 (guest/dwnewer.golden) の DWRITE_FONT_METRICS1。
const SEGOE: [u8; 48] = [0x00, 0x08, 0xa2, 0x08, 0x02, 0x02, 0x00, 0x00, 0x9a, 0x05, 0x00, 0x04, 0x4e, 0xff, 0x77, 0x00, 0x12, 0x02, 0x66, 0x00, 0x6b, 0xfb, 0x63, 0x0a, 0xfe, 0x0f, 0xb6, 0xfc, 0x00, 0x00, 0xe5, 0xfe, 0x9a, 0x05, 0x33, 0x05, 0x00, 0x00, 0xd1, 0x03, 0x9a, 0x05, 0x33, 0x05, 0x00, 0x00, 0x00, 0x00];
const SEGOE_SLANTED: [u8; 48] = [0x00, 0x08, 0xa2, 0x08, 0x02, 0x02, 0x00, 0x00, 0x9a, 0x05, 0x00, 0x04, 0x4e, 0xff, 0x77, 0x00, 0x12, 0x02, 0x66, 0x00, 0x4c, 0xfa, 0x63, 0x0a, 0x85, 0x13, 0xb6, 0xfc, 0x9f, 0xff, 0xe5, 0xfe, 0x9a, 0x05, 0x33, 0x05, 0x4c, 0x01, 0xd1, 0x03, 0x9a, 0x05, 0x33, 0x05, 0x00, 0x00, 0x00, 0x00];

proptest! {
    #[test]
    fn metrics_without_a_slant_are_the_tables(design: [u16; 10], bounds: [i16; 4], scripts: [i16; 8], selection: u16) {
        let bytes = metrics1(Designed { design, bounds, scripts, selection, slanted: false });
        let word = |at: usize| i16::from_le_bytes([bytes[at], bytes[at.wrapping_add(1)]]);
        let [left, bottom, right, top] = bounds;
        prop_assert_eq!([word(20), word(22), word(24), word(26)], [left, top, right, bottom]);
        prop_assert_eq!(word(30), 0_i16.saturating_sub(scripts[3]));
        prop_assert_eq!([word(28), word(36), word(38)], [scripts[2], scripts[6], scripts[7]]);
        prop_assert_eq!(bytes[44], u8::from(selection & 0x80 != 0));
    }

    #[test]
    fn a_slant_moves_by_the_height(bounds in any::<[i8; 4]>()) {
        let bounds = bounds.map(i16::from);
        let bytes = metrics1(Designed { design: [0; 10], bounds, scripts: [0; 8], selection: 0, slanted: true });
        let [left, bottom, right, top] = bounds;
        let moved = |across: i16, high: i16| i32::from(across).wrapping_mul(256).wrapping_add(i32::from(high).wrapping_mul(87)).div_euclid(256);
        prop_assert_eq!(i32::from(i16::from_le_bytes([bytes[20], bytes[21]])), moved(left, bottom));
        prop_assert_eq!(i32::from(i16::from_le_bytes([bytes[24], bytes[25]])), moved(right, top));
    }

    #[test]
    fn only_a_face_has_glyph_runs(this in 0_u32..16, count: u32) {
        let table = showing("segoeui.ttf", 0);
        let mut memory = memory();
        let args = (ComObject(this), DataLength(if this == 3 { 0 } else { count }), Va::new(0), Va::new(OUT));
        let advances = get_design_glyph_advances(glyphs(&table, &[], &mut memory), (args.0, args.1, args.2, args.3, Bool32(0)));
        let kerning = get_kerning_pair_adjustments(glyphs(&table, &[], &mut memory), args);
        prop_assert_eq!(advances.is_ok(), this == 3);
        prop_assert_eq!(kerning.is_ok(), this == 3);
        prop_assert!(has_kerning_pairs(glyphs(&table, &[], &mut memory), (args.0,)).is_err());
    }

    #[test]
    fn a_strange_pointer_is_refused(this in 6_u32.., point: u32) {
        let table = showing("segoeui.ttf", 0);
        let mut memory = memory();
        let refused = Err(Halt::Refused(DwriteCase::NotObject.into()));
        prop_assert_eq!(get_metrics1(glyphs(&table, &[], &mut memory), (ComObject(this), Va::new(OUT))), refused);
        prop_assert_eq!(has_character_now(glyphs(&table, &[], &mut memory), (ComObject(this), Number(point))), refused);
    }
}

#[test]
fn the_methods_answer_from_the_tables() {
    let files = [file("segoeui.ttf"), file("msgothic.ttc")];
    for (added, expected) in [(0, SEGOE), (OBLIQUE, SEGOE_SLANTED)] {
        let table = showing("segoeui.ttf", added);
        for this in [3, 5] {
            let mut memory = memory();
            let answer = get_metrics1(glyphs(&table, &files, &mut memory), (ComObject(this), Va::new(OUT)));
            assert_eq!(answer, Ok(Answer::new(0)));
            assert_eq!(read(&memory, OUT, 48), expected);
        }
    }
    let table = showing("segoeui.ttf", 0);
    let mut memory = memory();
    assert_eq!(get_panose(glyphs(&table, &files, &mut memory), (ComObject(5), Va::new(OUT))), Ok(Answer::new(0)));
    assert_eq!(read(&memory, OUT, 10), [2, 11, 5, 2, 4, 2, 4, 2, 2, 3]);
    assert_eq!(is_monospaced(glyphs(&table, &files, &mut memory), (ComObject(5),)), Ok(Answer::new(0)));
    assert_eq!(has_character_now(glyphs(&table, &files, &mut memory), (ComObject(3), Number(0x41))), Ok(Answer::new(1)));
    assert_eq!(has_character_now(glyphs(&table, &files, &mut memory), (ComObject(3), Number(0x11_0000))), Ok(Answer::new(0)));
    let gothic = showing("msgothic.ttc", 0);
    assert_eq!(is_monospaced(glyphs(&gothic, &files, &mut memory), (ComObject(3),)), Ok(Answer::new(1)));
}

#[test]
fn advances_and_kerning_answer_from_the_tables() {
    let files = [file("segoeui.ttf")];
    let table = showing("segoeui.ttf", 0);
    let mut memory = memory();
    let glyph = [36_u8, 0, 57, 0];
    for (at, byte) in (OUT + 0x80..).zip(glyph) {
        memory.insert(at, byte);
    }
    let asked = (ComObject(3), DataLength(2), Va::new(OUT + 0x80), Va::new(OUT));
    assert_eq!(get_design_glyph_advances(glyphs(&table, &files, &mut memory), (asked.0, asked.1, asked.2, asked.3, Bool32(0))), Ok(Answer::new(0)));
    assert_eq!(read(&memory, OUT, 8), [0x29, 0x05, 0, 0, 0xf8, 0x04, 0, 0]);
    assert_eq!(get_kerning_pair_adjustments(glyphs(&table, &files, &mut memory), asked), Ok(Answer::new(0)));
    assert_eq!(read(&memory, OUT, 8), [0x8b, 0xff, 0xff, 0xff, 0, 0, 0, 0]);
    assert_eq!(has_kerning_pairs(glyphs(&table, &files, &mut memory), (ComObject(3),)), Ok(Answer::new(1)));
    let none = (ComObject(3), DataLength(2), Va::new(0), Va::new(OUT));
    assert_eq!(get_kerning_pair_adjustments(glyphs(&table, &files, &mut memory), none), Ok(Answer::new(0x8007_0057)));
    assert_eq!(read(&memory, OUT, 8), [0; 8]);
    let empty = (ComObject(3), DataLength(0), Va::new(0), Va::new(0), Bool32(1));
    assert_eq!(get_design_glyph_advances(glyphs(&table, &files, &mut memory), empty), Ok(Answer::new(0)));
    assert!(get_design_glyph_advances(glyphs(&table, &files, &mut memory), (ComObject(5), DataLength(0), Va::new(0), Va::new(0), Bool32(0))).is_err());
}

/// 機械のどの書体でも、post の isFixedPitch と PANOSE の字幅の型 (等幅は 9) は同じことを言う。違う書体を足したら、IsMonospacedFont がどちらを読むかを測り直す。
#[test]
fn the_fixed_pitch_and_the_panose_agree() {
    let mut seen = 0;
    for (name, bytes) in sake_testkit::machine_fonts().unwrap() {
        if std::path::Path::new(name).extension().is_some_and(|kind| kind.eq_ignore_ascii_case("fon")) {
            continue;
        }
        let file = FontFile::parse(&bytes).unwrap();
        for face in 0..file.faces.len() {
            let post = file.table(face, *b"post").unwrap();
            let os2 = file.table(face, *b"OS/2").unwrap();
            let fixed = u32::from_be_bytes(*post.get(12..).and_then(|rest| rest.first_chunk()).unwrap()) != 0;
            assert_eq!(fixed, os2[35] == 9, "{name} {face}");
            seen += 1;
        }
    }
    assert!(seen > 20);
}

/// 範囲の数は全て、書くのは上限まで。書き出し先が無くて上限があれば E_INVALIDARG。
#[test]
fn ranges_answer_up_to_the_limit() {
    let (table, files) = (showing("verdana.ttf", 0), vec![file("verdana.ttf")]);
    let mut memory = memory();
    let mut asked = |max, out| get_unicode_ranges(glyphs(&table, &files, &mut memory), (ComObject(3), DataLength(max), Va::new(out), Va::new(OUT))).unwrap();
    assert_eq!(asked(0, 0), Answer::new(0x8007_007A));
    assert_eq!(asked(1, OUT + 4), Answer::new(0x8007_007A));
    assert_eq!(read(&memory, OUT, 16), [106, 0, 0, 0, 0x20, 0, 0, 0, 0x7E, 0, 0, 0, 0xAA, 0xAA, 0xAA, 0xAA]);
    assert_eq!(get_unicode_ranges(glyphs(&table, &files, &mut memory), (ComObject(5), DataLength(5), Va::new(0), Va::new(OUT))), Ok(Answer::new(0x8007_0057)));
    assert_eq!(read(&memory, OUT, 4), [0; 4]);
}

/// 斜体の模倣のキャレットは、em と em の 87/256 の傾き。
#[test]
fn the_caret_leans_with_the_slant() {
    let files = vec![file("verdana.ttf")];
    for (added, expected) in [(0, [1, 0, 0, 0, 0, 0]), (2, [0, 8, 0xB8, 2, 0, 0])] {
        let table = showing("verdana.ttf", added);
        let mut memory = memory();
        assert_eq!(get_caret_metrics(glyphs(&table, &files, &mut memory), (ComObject(3), Va::new(OUT))), Ok(Answer::new(0)));
        assert_eq!(read(&memory, OUT, 6), expected);
    }
}

/// MS Gothic は縦の字形を持つ。機械の書体に色の表は無い。
#[test]
fn colors_and_vertical_forms_come_from_the_tables() {
    let (table, files) = (showing("msgothic.ttc", 0), vec![file("msgothic.ttc")]);
    let mut memory = memory();
    let this = (ComObject(3),);
    assert_eq!(has_vertical_glyph_variants(glyphs(&table, &files, &mut memory), this), Ok(Answer::new(1)));
    for method in [is_color_font, get_color_palette_count, get_palette_entry_count] {
        assert_eq!(method(glyphs(&table, &files, &mut memory), this), Ok(Answer::new(0)));
    }
}

/// 機械の書体は手元にある。文字は書体に全てあるときだけ。
#[test]
fn machine_fonts_are_local() {
    let (table, files) = (showing("verdana.ttf", 0), vec![file("verdana.ttf")]);
    let mut memory = memory();
    assert_eq!(get_locality(glyphs(&table, &files, &mut memory), (ComObject(5),)), Ok(Answer::new(2)));
    assert_eq!(is_glyph_local(glyphs(&table, &files, &mut memory), (ComObject(3), Number(0xFFFF))), Ok(Answer::new(1)));
    for (at, byte) in (OUT + 0x80..).zip([0x41_u32, 0x6F22, 0x11_0000].into_iter().flat_map(u32::to_le_bytes)) {
        memory.insert(at, byte);
    }
    let asked = |count, items| (ComObject(3), Va::new(items), DataLength(count), Bool32(0), Va::new(OUT));
    for (count, items, hr, local) in [(0, 0, 0, 1), (1, OUT + 0x80, 0, 1), (3, OUT + 0x80, 0, 0), (3, 0, 0x8007_0057, 0)] {
        assert_eq!(are_characters_local(glyphs(&table, &files, &mut memory), asked(count, items)), Ok(Answer::new(hr)));
        assert_eq!(read(&memory, OUT, 4), [local, 0, 0, 0]);
    }
    assert_eq!(are_glyphs_local(glyphs(&table, &files, &mut memory), asked(3, OUT + 0x80)), Ok(Answer::new(0)));
    assert_eq!(read(&memory, OUT, 4), [1, 0, 0, 0]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// 範囲の書き出しは上限と全体の少ないほうで、上限が足りないときだけ E_NOT_SUFFICIENT_BUFFER。
    #[test]
    fn the_written_ranges_stop_at_the_limit(max in 0_u32..130) {
        let (table, files) = (showing("verdana.ttf", 0), vec![file("verdana.ttf")]);
        let mut memory: sake_ordered::BTreeMap<u32, u8> = (OUT..OUT + 0x800).map(|at| (at, 0xAA)).collect();
        let asked = (ComObject(3), DataLength(max), Va::new(OUT + 4), Va::new(OUT));
        let hr = if max < 106 { 0x8007_007A } else { 0 };
        prop_assert_eq!(get_unicode_ranges(glyphs(&table, &files, &mut memory), asked), Ok(Answer::new(hr)));
        let written = max.min(106);
        prop_assert_eq!(memory.get(&(OUT.wrapping_add(4).wrapping_add(written.wrapping_mul(8)))).copied(), Some(0xAA));
        prop_assert_eq!(written == 0, memory.get(&OUT.wrapping_add(4)) == Some(&0xAA));
    }

    /// 文字もグリフも、手元にあるかは書体の対応のとおり。
    #[test]
    fn local_answers_follow_the_mapping(points in proptest::collection::vec(0_u32..0x2000, 0..6)) {
        let (table, files) = (showing("verdana.ttf", 0), vec![file("verdana.ttf")]);
        let mut memory = memory();
        for (at, byte) in (OUT + 0x80..).zip(points.iter().flat_map(|point| point.to_le_bytes())) {
            memory.insert(at, byte);
        }
        let asked = (ComObject(3), Va::new(OUT + 0x80), DataLength(u32::try_from(points.len()).unwrap()), Bool32(0), Va::new(OUT));
        let all = points.iter().all(|&point| files[0].glyph(0, point).unwrap() != 0);
        prop_assert_eq!(are_characters_local(glyphs(&table, &files, &mut memory), asked), Ok(Answer::new(0)));
        prop_assert_eq!(read(&memory, OUT, 4), vec![u8::from(all), 0, 0, 0]);
        prop_assert_eq!(are_glyphs_local(glyphs(&table, &files, &mut memory), asked), Ok(Answer::new(0)));
        prop_assert_eq!(read(&memory, OUT, 4), vec![1, 0, 0, 0]);
    }
}

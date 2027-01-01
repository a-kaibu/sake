use proptest::prelude::*;
use sake_font::sysface::FontFile;
use sake_winapi::args::{ComObject, Number};
use sake_winapi::guest::Va;

use super::calls::*;
use super::*;
use crate::collections::tests::every_font;
use crate::faces::calls::tests::{Held, OUT, glyphs, memory, read};

/// 機械のフォント `name` のファイル。
fn file(name: &str) -> FontFile {
    let bytes = sake_testkit::machine_font(name).unwrap();
    FontFile { machine: Some(name.to_owned()), ..FontFile::parse(&bytes).unwrap() }
}

/// ファイル `name` の書体に、模倣 `added` を足して持つ表。
fn showing(name: &str, added: u32) -> Held {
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

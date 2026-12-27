//! グリフにする扱いの試験。

use proptest::prelude::*;

use super::{BLANK, Glyphs, HIDDEN, LETTER, Letter, SHAPED, ZERO_WIDTH, glyph_of, takes, unshaped_mark, wants_digits};
use crate::itemize::{CONTROL, SPACE};
use crate::kinds::kind_of;

#[test]
fn controls_are_hidden_or_blank() {
    let control = u16::from(CONTROL);
    let kind = |unit| kind_of(unit).expect("測った文字");
    let found = |unit, own| glyph_of(Letter { unit, kind: kind(unit) }, control, Glyphs { own, blank: 3 });
    assert_eq!(found(0x09, Some(9)), (3, HIDDEN));
    assert_eq!(found(0x0A, None), (3, HIDDEN));
    assert_eq!(found(0x0D, None), (3, HIDDEN));
    assert_eq!(found(0x0D, Some(5)), (5, BLANK));
    assert_eq!(found(0x1C, Some(5)), (3, HIDDEN));
    assert_eq!(found(u16::from(b'a'), Some(5)), (3, HIDDEN));
    assert_eq!(found(0x0C, Some(5)), (5, BLANK));
    assert_eq!(found(0x07, None), (0, BLANK));
    assert_eq!(HIDDEN & ZERO_WIDTH, ZERO_WIDTH);
}

#[test]
fn a_part_takes_its_own_script() {
    let latin = kind_of(u16::from(b'a')).expect("測った文字");
    assert!(takes(latin, u16::from(latin.script)));
    assert!(takes(latin, u16::from(CONTROL)));
    assert!(takes(latin, 0));
    assert!(!takes(latin, 500));
    assert!(wants_digits(4) && wants_digits(6) && !wants_digits(5));
}

#[test]
fn unshaped_units_are_letters_or_blanks() {
    for unit in 0..=0xFFu16 {
        let Some(kind) = kind_of(unit) else { continue };
        let expected = match kind.script {
            CONTROL => None,
            SPACE => Some(BLANK),
            _ => Some(LETTER),
        };
        assert_eq!(unshaped_mark(kind), expected);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 制御文字の種類の他の部分は、いつも書体の番号 (無ければ 0) で、幅があり、空白の印は空白と改ページだけ。
    #[test]
    fn a_shaped_letter_keeps_its_own_glyph(unit in 0u16..=0xFF, script in 0u16..0x400, own: Option<u16>, blank: u16) {
        prop_assume!(script != u16::from(CONTROL));
        let Some(kind) = kind_of(unit) else { return Ok(()) };
        let (glyph, mark) = glyph_of(Letter { unit, kind }, script, Glyphs { own, blank });
        prop_assert_eq!(glyph, own.unwrap_or(0));
        prop_assert_eq!(mark & ZERO_WIDTH, 0);
        prop_assert_eq!(mark & !SHAPED == BLANK, unit == 0x0C || unit == 0x20);
    }

    /// 決まった形の無い種類は、その種類の文字だけを受け、制御文字の種類はどの文字も受ける。数字の書体を求めるのは 4 と 6 だけ。
    #[test]
    fn a_script_takes_its_own_units(unit in prop_oneof![0u16..=0xFF, Just(0x2640)], other in 0u16..=0xFF, script in prop_oneof![0u16..100, any::<u16>()]) {
        let (Some(kind), Some(other)) = (kind_of(unit), kind_of(other)) else { return Ok(()) };
        prop_assert!(takes(kind, u16::from(kind.script)) && takes(kind, u16::from(CONTROL)));
        let owned = [kind, other].iter().any(|kind| u16::from(kind.script) == script);
        prop_assert!(owned || takes(kind, script) == takes(other, script));
        prop_assert!(owned || script < 94 || !takes(kind, script));
        prop_assert_eq!(wants_digits(script), script | 2 == 6);
    }

    /// グリフにしない文字の印は、その文字を自分の種類でグリフにしたときの印と同じ。
    #[test]
    fn unshaped_units_are_marked_like_shaped_ones(unit in 0u16..=0xFF, own: Option<u16>) {
        let Some(kind) = kind_of(unit) else { return Ok(()) };
        let shaped = glyph_of(Letter { unit, kind }, u16::from(kind.script), Glyphs { own, blank: 0 }).1;
        prop_assert_eq!(unshaped_mark(kind), (kind.script != CONTROL).then_some(shaped & !SHAPED));
    }
}

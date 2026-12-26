//! グリフにする扱いの試験。

use proptest::prelude::*;

use super::{BLANK, HIDDEN, LETTER, SHAPED, ZERO_WIDTH, glyph_of, takes, unshaped_mark, wants_digits};
use crate::itemize::{CONTROL, SPACE};
use crate::kinds::kind_of;

#[test]
fn controls_are_hidden_or_blank() {
    let control = u16::from(CONTROL);
    let kind = |unit| kind_of(unit).expect("測った文字");
    let found = |unit, own| glyph_of(unit, kind(unit), control, own, 3);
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
        let (glyph, mark) = glyph_of(unit, kind, script, own, blank);
        prop_assert_eq!(glyph, own.unwrap_or(0));
        prop_assert_eq!(mark & ZERO_WIDTH, 0);
        prop_assert_eq!(mark & !SHAPED == BLANK, unit == 0x0C || unit == 0x20);
    }
}

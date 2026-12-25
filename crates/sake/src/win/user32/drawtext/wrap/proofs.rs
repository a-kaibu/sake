//! 折り返しの塊の規則の証明 (docs/proofs.tsv)。

use super::{Class, Open, class_of, joined};
use crate::win::cases::User32Case;

/// 空白は 0x20 だけ、ASCII の種類は `Word` か `WordEnd`、全角の範囲は `Wide` か `WideEnd`。かなと漢字は行の頭に来られる。
#[kani::proof]
#[kani::unwind(1)]
fn user_wrap_class() {
    let letter: u16 = kani::any();
    match class_of(letter) {
        Ok(Class::Blank) => assert_eq!(letter, 0x20),
        Ok(Class::Word) => assert!(letter > 0x20 && letter < 0x7F || letter >= 0xFF61 && letter <= 0xFF9F),
        Ok(Class::WordEnd) => assert!(letter > 0x20 && letter < 0x7F && !letter.to_le_bytes()[0].is_ascii_alphanumeric() || letter == 0xB0),
        Ok(Class::Wide) => assert!((letter == 0x201C || letter >= 0x3000) && !(letter >= 0xFF61 && letter <= 0xFF9F)),
        Ok(Class::WideEnd) => assert!(letter >= 0x2018 && !(letter >= 0x4E00 && letter <= 0x9FFF) && !(letter >= 0x3041 && letter <= 0x3093)),
        Err(case) => assert!(case == User32Case::UnmeasuredWrapLetter && !(letter >= 0x4E00 && letter <= 0x9FFF)),
    }
    kani::cover!(class_of(letter) == Ok(Class::WideEnd));
}

/// 任意の種類。
fn class() -> Class {
    match kani::any::<u8>() % 5 {
        0 => Class::Blank,
        1 => Class::Word,
        2 => Class::WordEnd,
        3 => Class::Wide,
        _ => Class::WideEnd,
    }
}

/// 三つの文字の続きで、全角の文字は行の頭に来られない文字を一つだけ取り込み、空白の前後は必ず塊の境。
#[kani::proof]
#[kani::unwind(1)]
fn user_wrap_unit() {
    let (first, second, third) = (class(), class(), class());
    let (starts, open) = joined(Open::Nothing, first);
    assert!(starts);
    let (second_starts, open) = joined(open, second);
    let (third_starts, _) = joined(open, third);
    let wide = |class: Class| class == Class::Wide || class == Class::WideEnd;
    let ends = |class: Class| class == Class::WordEnd || class == Class::WideEnd;
    let word = |class: Class| class == Class::Word || class == Class::WordEnd;
    assert_eq!(second_starts, !(wide(first) && ends(second) || word(first) && word(second)));
    if wide(first) && ends(second) {
        assert!(third_starts);
    }
    if second == Class::Blank {
        assert!(second_starts && third_starts);
    }
    kani::cover!(!second_starts && third_starts);
}

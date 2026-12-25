//! 文書の並べ方の部品の Kani の検証。

use super::{Class, alphanumeric, class_of, linked, splits, tab_after};

#[kani::proof]
#[kani::unwind(1)]
fn user_document_tab() {
    let x: i16 = kani::any();
    let x = i32::from(x);
    let Some(stop) = tab_after(x) else { return assert!(x < 0) };
    assert!(x >= 0);
    assert!(stop > x && stop - x <= 48 && stop % 48 == 0);
}

#[kani::proof]
#[kani::unwind(1)]
fn user_document_link_letters() {
    let letter: u16 = kani::any();
    let letter_or_digit = u8::try_from(letter).is_ok_and(|byte| byte.is_ascii_alphanumeric());
    assert_eq!(alphanumeric(letter), letter_or_digit);
    let marked = matches!(letter, 0x2E | 0x2F | 0x3A | 0x3D | 0x3F | 0x40 | 0x5F);
    assert_eq!(linked(letter), letter_or_digit || marked);
}

#[kani::proof]
#[kani::unwind(1)]
fn user_document_class() {
    let letter: u16 = kani::any();
    let class = class_of(letter);
    if alphanumeric(letter) {
        assert_eq!(class, Some(Class::Word));
    }
    assert_eq!(class == Some(Class::Blank), letter == 0x20);
    assert_eq!(class == Some(Class::Tab), letter == 0x09);
    if letter < 0x20 && letter != 0x09 {
        assert_eq!(class, None);
    }
    if matches!(class, Some(Class::Word | Class::Hyphen | Class::Inner | Class::Shut | Class::Quote | Class::Right)) {
        assert!(letter > 0x20 && letter < 0x7F);
    }
    if matches!(class, Some(Class::Wide | Class::Stop | Class::Closing)) {
        assert!(letter >= 0x80);
    }
}

const fn class(number: u8) -> Class {
    match number % 12 {
        0 => Class::Blank,
        1 => Class::Tab,
        2 => Class::Word,
        3 => Class::Hyphen,
        4 => Class::Wide,
        5 => Class::Inner,
        6 => Class::Shut,
        7 => Class::Stop,
        8 => Class::Closing,
        9 => Class::Opening,
        10 => Class::Quote,
        _ => Class::Right,
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn user_document_splits() {
    let (before, after) = (class(kani::any()), class(kani::any()));
    let answer = splits(before, after);
    if after == Class::Blank {
        assert_eq!(answer, Some(false));
    }
    if answer == Some(true) {
        assert!(before != Class::Opening && before != Class::Tab);
        assert!(!matches!(after, Class::Closing | Class::Quote | Class::Inner | Class::Hyphen | Class::Right));
        assert!(!matches!(after, Class::Stop | Class::Shut) || before == Class::Blank);
    }
    if before == Class::Blank && after != Class::Blank {
        assert!(answer != Some(false));
    }
    match (before, after) {
        (Class::Word, Class::Word) => assert_eq!(answer, Some(false)),
        (Class::Wide, Class::Wide) | (Class::Word, Class::Wide) | (Class::Wide, Class::Word) => assert_eq!(answer, Some(true)),
        _ => {}
    }
}

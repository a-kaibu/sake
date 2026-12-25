//! COMBOBOX の欄の答えと作り方の Kani の検証。

use super::super::Creation;
use super::{Choice, answer, created};

#[kani::proof]
#[kani::unwind(1)]
fn user_choice_answers() {
    let (message, wparam, lparam): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    match answer(message, wparam, lparam) {
        Some(value) => {
            assert_eq!(value, if matches!(message, 0x000C | 0x007D | 0x0141 | 0x0147 | 0x014E) { u32::MAX } else { 0 });
            assert!(message != 0x014E || wparam == u32::MAX);
        }
        None => assert!(!matches!(message, 0x0002 | 0x0003 | 0x0005 | 0x000C | 0x0090)),
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn user_choice_styles() {
    let creation = Creation { style: kani::any(), ex_style: kani::any(), title: kani::any() };
    let made = created(creation);
    assert_eq!(made, (creation.style == 0x4421_0243 && creation.ex_style == 0x200).then_some(Choice { list: None }));
}

//! ANSI の文字の種類と写しの純な関数の証明。

use super::{Region, narrowed, region, western_back};
use crate::codepage::western_unit;
use crate::codepage::CodePage;

/// 全ての地域で、測った四つだけに答え、0 は実行の既定のコードページ、0x7777 だけが誤りであること。
#[kani::proof]
#[kani::unwind(1)]
fn ansi_regions() {
    let locale: u32 = kani::any();
    let default = if kani::any() { CodePage::Japanese } else { CodePage::Western };
    let got = region(locale, default);
    assert_eq!(got.is_some(), matches!(locale, 0 | 0x409 | 0x411 | 0x7777));
    assert_eq!(got == Some(Region::Bad), locale == 0x7777);
    assert!(locale != 0 || got == Some(Region::Known(default)));
    assert!(locale != 0x409 || got == Some(Region::Known(CodePage::Western)));
    assert!(locale != 0x411 || got == Some(Region::Known(CodePage::Japanese)));
}

/// 全ての 256 バイトで、1252 の単位にして戻すと同じバイトになること。
#[kani::proof]
#[kani::unwind(28)]
fn ansi_western_round_trip() {
    let byte: u8 = kani::any();
    assert_eq!(western_back(western_unit(byte)), Some(byte));
    assert_eq!(western_back(0x191), Some(0x83));
}

/// 任意の二つの単位と 0 から 3 バイトの入れ物で、1252 のバイトは入る分だけの初めの部分で、足りないときだけ止まった印が立つこと。
#[kani::proof]
#[kani::unwind(28)]
fn ansi_narrowed_fits() {
    let units: [u16; 2] = kani::any();
    let limited: bool = kani::any();
    let room: usize = kani::any();
    kani::assume(room <= 3);
    let got = narrowed(&units, CodePage::Western, limited.then_some(room));
    let whole = (western_back(units[0]), western_back(units[1]));
    let kept = if limited && room < 2 { room } else { 2 };
    match (whole, got) {
        ((Some(first), Some(second)), Some(narrow)) => {
            assert_eq!(narrow.short, kept < 2);
            assert_eq!(narrow.bytes.len(), kept);
            assert!(kept < 1 || narrow.bytes[0] == first);
            assert!(kept < 2 || narrow.bytes[1] == second);
        }
        // 表に無い文字は、その前に入れ物が尽きたときだけ断らない。
        ((Some(_), None), Some(narrow)) => assert!(narrow.short && kept == 0),
        ((None, _), got) => assert!(got.is_none()),
        ((Some(_), Some(_)), None) => panic!("表にある文字を断った"),
        ((Some(_), None), None) => assert!(kept > 0),
    }
}

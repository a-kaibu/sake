//! アクセラレータのキーの合い方と、WM_CHAR の文字の読み方の、任意の値についての性質。

use super::{FALT, FCONTROL, FSHIFT, FVIRTKEY, Input, JAPANESE_DEFAULT, NEVER_TYPED, Row, japanese_units, matches, typed_bytes};
use crate::run::CodePage;
use crate::win::kernel32::codepage::cp932;

/// 任意の行・キー・修飾: 合うのは、行の種類とキーの種類が同じで、値の全体が等しく、見る修飾が一つずつ等しいときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_accel_matching() {
    let row = Row { flags: kani::any(), key: kani::any(), cmd: kani::any() };
    let (value, held): (u32, u8) = kani::any();
    let same = |flag: u8| (row.flags & flag != 0) == (held & flag != 0);
    let equal = u16::try_from(value) == Ok(row.key);
    let virtual_row = row.flags & FVIRTKEY != 0;
    assert_eq!(matches(row, Input::Virtual(value), held), virtual_row && equal && same(FSHIFT) && same(FCONTROL) && same(FALT));
    assert_eq!(matches(row, Input::Char(value), held), !virtual_row && equal && same(FALT));
}

/// 任意の二バイト: 先頭のバイトから始まれば一つの単位で、二つ目は 0。他は一つ目が次のバイトに依らず、終わりの先頭のバイトは 0。
#[kani::proof]
#[kani::unwind(5)]
fn user_accel_japanese_pair() {
    let (first, second, other): (u8, u8, u8) = kani::any();
    let [unit, next] = japanese_units([first, second]);
    if cp932::is_lead(first) {
        assert_eq!(next, 0);
        assert!(unit != 0);
        if second < 0x40 {
            assert_eq!(unit, JAPANESE_DEFAULT);
        }
    } else {
        assert_eq!(unit, japanese_units([first, other])[0]);
        assert!(!cp932::is_lead(second) || next == 0);
        assert!(!first.is_ascii() || unit == u16::from(first));
    }
}

/// 任意の wParam: 上位の 16 ビットは読むバイトを変えない。日本語の設定の WM_CHAR だけは、最上位のビットが立てばどの文字でもなく、上位のバイトが
/// あればそこから読む。
#[kani::proof]
#[kani::unwind(1)]
fn user_accel_typed_bytes() {
    let (wparam, system): (u32, bool) = kani::any();
    let japanese: bool = kani::any();
    let pages = if japanese { CodePage::Japanese } else { CodePage::Western };
    let (low, high) = ((wparam & 0xFF) as u8, (wparam >> 8 & 0xFF) as u8);
    let read = typed_bytes(pages, wparam, system);
    if japanese && !system {
        assert_eq!(read, (wparam & NEVER_TYPED == 0).then_some(if high == 0 { [low, 0] } else { [high, low] }));
    } else {
        assert_eq!(read, Some([low, high]));
    }
}

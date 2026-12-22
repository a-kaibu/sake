//! VARIANT の型の証明。Windows 実機との照合は guest/variant.c の縦断試験。

use super::{BSTR, Clearing, clearing, number};

/// 任意の型と値の語で: 文字列を解放するのは VT_BSTR だけ、断るのは 15・24・77 だけで、整数として読める型はどれも手放すものが無い。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_variant_clearing() {
    let (kind, low, high): (u16, u32, u32) = kani::any();
    let answer = clearing(kind, low);
    assert_eq!(answer == Some(Clearing::Text), kind == BSTR);
    assert_eq!(answer == Some(Clearing::Refused), matches!(kind, 15 | 24 | 77));
    if number(kind, low, high).is_some() {
        assert_eq!(answer, Some(Clearing::Nothing));
    }
}

/// 任意の値の語で: 読むのは型の幅の分だけで、上の語は 64 ビットの型だけが見る。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_variant_number() {
    let (kind, low, high): (u16, u32, u32) = kani::any();
    let Some(read) = number(kind, low, high) else {
        assert!(!matches!(kind, 2 | 3 | 11 | 17 | 19 | 20));
        return;
    };
    let width = match kind {
        17 => 8,
        2 | 11 => 16,
        3 | 19 => 32,
        _ => 64,
    };
    let raw = u64::from(low) | u64::from(high) << 32;
    let kept = if width == 64 { raw } else { raw & ((1u64 << width) - 1) };
    let shift = 64 - width;
    let expected = if matches!(kind, 17 | 19) { kept as i64 } else { ((kept << shift) as i64) >> shift };
    assert_eq!(read, expected);
}

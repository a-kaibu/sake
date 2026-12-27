//! 部分文字列を探す規則 ([`super::rules`]) の性質。Windows 実機との照合は格子 (guest/strgrid.h) と表 (guest/strfold0.c から
//! strfold7.c・strsame.c・strkind.c・strmark.c) の試験 (find/tests.rs)。

use super::{Piece, offset, prepared};
use super::matching::units_of;
use sake::win::error::WinError;

/// 準備をしなければ最後のエラーを変えず、すれば 0 か、読み込みが書く値になる。両方の準備の順は StrStrA だけが逆。
#[kani::proof]
#[kani::unwind(1)]
fn find_first_errors() {
    let (converted, sorted, alone): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let left = WinError::FILE_NOT_FOUND;
    let error = prepared(if converted { Some(left) } else { None }, sorted, alone);
    assert!(error.is_none() == (!converted && !sorted));
    if let Some(error) = error {
        assert!((error == left) == (converted && !(sorted && alone)));
        assert!(error == left || error == WinError::SUCCESS);
    }
}

/// 字の列の長さは、終わりの字の初めと幅の和。
#[kani::proof]
#[kani::unwind(3)]
fn find_window_lengths() {
    let at: usize = kani::any();
    kani::assume(at < 0x1_0000);
    let pair: bool = kani::any();
    let piece = Piece { at, code: kani::any(), unit: kani::any(), head: kani::any(), pair };
    assert!(piece.width() == if pair { 2 } else { 1 });
    assert!(units_of(&[piece]) == at + piece.width());
    assert!(units_of(&[]) == 0);
}

/// 終わりの位置は、文字列の中の単位の境のアドレスのときだけあり、その位置のアドレスは終わりの引数に戻る。
#[kani::proof]
#[kani::unwind(2)]
fn find_last_offsets() {
    let (text, last): (u32, u32) = (kani::any(), kani::any());
    let len: usize = kani::any_where(|&len: &usize| len <= 0x1000_0000);
    let wide: bool = kani::any();
    if let Some(at) = offset(text, last, len, wide) {
        assert!(at <= len);
        let bytes = if wide { at * 2 } else { at };
        assert!(u64::from(text) + bytes as u64 == u64::from(last));
    } else {
        assert!(last < text || (wide && (last - text) % 2 == 1) || (last - text) as usize / if wide { 2 } else { 1 } > len);
    }
}

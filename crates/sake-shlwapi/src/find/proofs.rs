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

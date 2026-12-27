//! 初めての準備が最後のエラーを変える規則の性質。探す規則は `sake_shlwapi_core::find::text` にある。

use super::prepared;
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

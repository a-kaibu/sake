//! RegOpenKeyA の空の名前で書くハンドル (`empty_name_handle`) と RegEnumValueA の答え (`value_listing`) の性質。
//! Windows 実機との照合は guest/regopen.c の縦断試験。

use super::answers::{empty_name_handle, value_listing};

/// 空の名前は予め決まったキーだけがそのハンドルを返し、値の無いキーの列挙は ERROR_NO_MORE_ITEMS (259)。
#[kani::proof]
#[kani::unwind(1)]
fn registry_open_answers() {
    let key: u32 = kani::any();
    match empty_name_handle(key) {
        Some(same) => assert!(same == key && key >= 0x8000_0000),
        None => assert!(key < 0x8000_0000),
    }
    let values: usize = kani::any();
    assert_eq!(value_listing(values), if values == 0 { Some(259) } else { None });
}

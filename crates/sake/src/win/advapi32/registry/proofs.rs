//! RegOpenKeyA の空の名前で書くハンドル (`empty_name_handle`) と RegEnumValueA の答え (`value_listing`) の性質。
//! Windows 実機との照合は guest/regopen.c の縦断試験。

use super::answers::{View, empty_name_handle, value_listing, view_of};
use super::names::{Spelling, segment};

/// 空の名前は予め決まったキーだけがそのハンドルを返し、値の無いキーの列挙は ERROR_NO_MORE_ITEMS (259)。
#[kani::proof]
#[kani::unwind(1)]
fn registry_open_answers() {
    let key: u32 = kani::any();
    match empty_name_handle(key) {
        Some(same) => assert!(same == key && key >= 0x8000_0000),
        None => assert!(key < 0x8000_0000),
    }
    let access: u32 = kani::any();
    match view_of(key, access) {
        Some(View::Own) => assert!(access & 0x100 == 0 && (access & 0x200 == 0 || key == 0x8000_0002)),
        Some(View::Machine64) => assert!(access & 0x300 == 0x100 && key == 0x8000_0002),
        Some(View::Both) => assert!(access & 0x300 == 0x300 && key == 0x8000_0002),
        None => assert!(access & 0x300 != 0 && key != 0x8000_0002),
    }
    let values: u32 = kani::any();
    let index: u32 = kani::any();
    let ordered: bool = kani::any();
    match value_listing(values, index, ordered) {
        Some(Some(status)) => assert!(status == 259 && (values == 0 || (ordered && index >= values))),
        Some(None) => assert!(values > 0 && !ordered),
        None => assert!(ordered && index < values),
    }
}

/// 空でない区切りはどちらの読み方も残し、空の区切りは `Open` が飛ばして `Strict` が断る。
#[kani::proof]
#[kani::unwind(1)]
fn registry_name_segments() {
    let open: bool = kani::any();
    let empty: bool = kani::any();
    let spelling = if open { Spelling::Open } else { Spelling::Strict };
    assert_eq!(segment(spelling, empty), if !empty { Some(true) } else if open { Some(false) } else { None });
}

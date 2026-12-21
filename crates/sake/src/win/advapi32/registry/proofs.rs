//! RegOpenKeyA の空の名前で書くハンドル (`empty_name_handle`) と RegEnumValueA の答え (`value_listing`) の性質。
//! Windows 実機との照合は guest/regopen.c の縦断試験。

use super::answers::{empty_name_handle, value_listing};
use super::names::{Spelling, segment};
use super::rights::KeyRights;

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

/// 空でない区切りはどちらの読み方も残し、空の区切りは `Open` が飛ばして `Strict` が断る。
#[kani::proof]
#[kani::unwind(1)]
fn registry_name_segments() {
    let open: bool = kani::any();
    let empty: bool = kani::any();
    let spelling = if open { Spelling::Open } else { Spelling::Strict };
    assert_eq!(segment(spelling, empty), if !empty { Some(true) } else if open { Some(false) } else { None });
}

/// 個別の権利はその使い方だけを許し、総称と最大の権利は含む使い方を全て許す。他のビットは何も許さない。
#[kani::proof]
#[kani::unwind(1)]
fn registry_key_rights() {
    let access: u32 = kani::any();
    let rights = KeyRights::of(access);
    let bit = |at: u32| access >> at & 1 == 1;
    let every = bit(28) || bit(25);
    assert_eq!(rights.query(), bit(0) || bit(31) || every);
    assert_eq!(rights.set(), bit(1) || bit(30) || every);
    assert_eq!(rights.enumerate(), bit(3) || bit(31) || every);
}

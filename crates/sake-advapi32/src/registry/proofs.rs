//! RegOpenKeyA の空の名前で書くハンドル (`empty_name_handle`) と RegEnumValueA の答え (`value_listing`) の性質。
//! Windows 実機との照合は guest/regopen.c の縦断試験。

use super::answers::{Delivery, Listing, View, delivery, empty_name_handle, value_listing, view_of};
use super::names::{Spelling, segment};
use sake::win::handles::key::KeyRights;

/// 空の名前は予め決まったキーだけがそのハンドルを返し、値の無いキーの列挙は 終わり。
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
        Some(View::Own) => assert!(access & 0x300 == 0 || (key == 0x8000_0001 && access & 0x300 != 0x300) || (key == 0x8000_0002 && access & 0x300 == 0x200)),
        Some(View::Machine64) => assert!(access & 0x300 == 0x100 && key == 0x8000_0002),
        Some(View::Both) => assert!(access & 0x300 == 0x300 && matches!(key, 0x8000_0001 | 0x8000_0002)),
        None => assert!(access & 0x300 != 0 && !matches!(key, 0x8000_0001 | 0x8000_0002)),
    }
    let values: u32 = kani::any();
    let index: u32 = kani::any();
    let ordered: bool = kani::any();
    match value_listing(values, index, ordered) {
        Listing::End => assert!(values == 0 || (ordered && index >= values)),
        Listing::Unordered => assert!(values > 0 && !ordered),
        Listing::Value => assert!(ordered && index < values),
    }
}

/// 中身を書くのは二つの受け取り先があって入れ物が足りるときだけで、足りないときだけ ERROR_MORE_DATA。
#[kani::proof]
#[kani::unwind(1)]
fn registry_query_delivery() {
    let size: u32 = kani::any();
    let data: u32 = kani::any();
    let capacity: u32 = kani::any();
    let needed: u32 = kani::any();
    let got = delivery(size, data, capacity, needed);
    assert!((got == Delivery::Kind) == (size == 0));
    assert!((got == Delivery::Size) == (size != 0 && data == 0));
    assert!((got == Delivery::More) == (size != 0 && data != 0 && capacity < needed));
    assert!((got == Delivery::Contents) == (size != 0 && data != 0 && capacity >= needed));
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

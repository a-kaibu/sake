//! RegOpenKeyA の空の名前で書くハンドル (`empty_name_handle`) と 列挙の名前の入れ物 (`name_room`) の性質。
//! Windows 実機との照合は guest/regopen.c の縦断試験。

use sake_winapi::args::{AccessMask, Capacity, Hkey};
use sake_winapi::guest::Va;

use crate::answers::{Buffer, Delivery, Lengths, Room, Slot, View, delivery, empty_name_handle, name_room, value_slot, view_of};
use sake_winapi::encoding::Encoding;
use crate::names::{Spelling, segment};
use sake_kernel32_core::handles::key::KeyRights;

/// 空の名前は予め決まったキーだけがそのハンドルを返し、名前の入れ物は 0 まで入るときだけ成功する。
#[kani::proof]
#[kani::unwind(1)]
fn registry_open_answers() {
    let key: u32 = kani::any();
    match empty_name_handle(key) {
        Some(same) => assert!(same == key && key >= 0x8000_0000),
        None => assert!(key < 0x8000_0000),
    }
    let access: u32 = kani::any();
    match view_of(Hkey(key), AccessMask(access)) {
        Some(View::Own) => assert!(access & 0x300 == 0 || (key == 0x8000_0001 && access & 0x300 != 0x300)),
        Some(View::Machine32) => assert!(access & 0x300 == 0x200 && key == 0x8000_0002),
        Some(View::Machine64) => assert!(access & 0x300 == 0x100 && key == 0x8000_0002),
        Some(View::Both) => assert!(access & 0x300 == 0x300 && matches!(key, 0x8000_0001 | 0x8000_0002)),
        None => assert!(access & 0x300 != 0 && !matches!(key, 0x8000_0001 | 0x8000_0002)),
    }
    let room: u32 = kani::any();
    let length: u32 = kani::any();
    let units: u32 = kani::any();
    let chars = if kani::any() { Encoding::Ansi } else { Encoding::Wide };
    match name_room(chars, Capacity(room), Lengths { units, length }) {
        Room::Fits => assert!(room > length),
        Room::Cut => assert!(chars == Encoding::Ansi && room <= length && room >= units && room > 0),
        Room::Short => assert!(room <= length),
    }
}

/// 中身を書くのは二つの受け取り先があって入れ物が足りるときだけで、足りないときだけ ERROR_MORE_DATA。
#[kani::proof]
#[kani::unwind(1)]
fn registry_query_delivery() {
    let named: bool = kani::any();
    let room: u32 = kani::any();
    let held: u32 = kani::any();
    let wanted: u32 = kani::any();
    match value_slot(named, Buffer { at: Va::new(room), capacity: held }, wanted) {
        Slot::More => assert!(!named || (room != 0 && held < wanted)),
        Slot::Sizes => assert!(named && room == 0),
        Slot::Contents => assert!(named && room != 0 && held >= wanted),
    }
    let size: u32 = kani::any();
    let data: u32 = kani::any();
    let capacity: u32 = kani::any();
    let needed: u32 = kani::any();
    let got = delivery(Va::new(size), Buffer { at: Va::new(data), capacity }, needed);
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

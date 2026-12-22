//! マウスのデータの形式 (dinput.lib の `c_dfDIMouse`) と状態 (DIMOUSESTATE)。

use super::ids::{AXES, KEY};
use super::keyboard::{FORMAT_SIZE, OBJECT_SIZE};
use super::layout::{Axis, Layout, Place};
use crate::win::user32::Travel;

/// 状態の大きさ (三つの軸の 4 バイトずつと、四つのボタンの 1 バイトずつ)。
pub(super) const STATE_LEN: u32 = 16;
/// オブジェクトの数 (三つの軸と四つのボタン)。
const OBJECTS: u32 = 7;
/// DIDF_RELAXIS (軸は動きの量)。
const DIDF_RELAXIS: u32 = 2;
/// DIDFT_AXIS | DIDFT_ANYINSTANCE。
const ANY_AXIS: u32 = 0x00FF_FF03;
/// DIDFT_BUTTON | DIDFT_ANYINSTANCE。
const ANY_BUTTON: u32 = 0x00FF_FF0C;
/// DIDFT_OPTIONAL。
const OPTIONAL: u32 = 0x8000_0000;

/// DIDATAFORMAT の六つの語 (dwSize・dwObjSize・dwFlags・dwDataSize・dwNumObjs・rgodf) が `c_dfDIMouse` の頭か。
///
/// # 契約
/// - 後: `c_dfDIMouse` と同じ大きさ・旗・数なら真 @kani(dinput_mouse_format)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[flux_rs::spec(fn([u32; 6]) -> bool)]
pub(super) const fn is_mouse(words: [u32; 6]) -> bool {
    let [size, object_size, flags, data_size, count, _objects] = words;
    size == FORMAT_SIZE && object_size == OBJECT_SIZE && flags == DIDF_RELAXIS && data_size == STATE_LEN && count == OBJECTS
}

/// `index` 番目の DIOBJECTDATAFORMAT の、種類の GUID (`None` は NULL) と後ろの三つの語 (dwOfs・dwType・dwFlags) が `c_dfDIMouse` のものか。
///
/// # 契約
/// - 後: 0 から 2 は 4 バイトずつの X・Y・Z の軸で、Z だけは無くてもよい。3 から 6 は 12 バイト目からの種類を問わないボタンで、後の二つは無くてもよい。どれとも違えば偽 @test(sake::guests dinput5::the_default_host_matches_windows) @kani(dinput_mouse_format)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, Option<[u8; 16]>, [u32; 3]) -> bool)]
pub(super) fn is_part(index: u32, guid: Option<[u8; 16]>, words: [u32; 3]) -> bool {
    let [x, y, z] = AXES;
    let expected = match index {
        0 => (Some(x), [0, ANY_AXIS, 0]),
        1 => (Some(y), [4, ANY_AXIS, 0]),
        2 => (Some(z), [8, OPTIONAL | ANY_AXIS, 0]),
        3 => (None, [12, ANY_BUTTON, 0]),
        4 => (None, [13, ANY_BUTTON, 0]),
        5 => (None, [14, OPTIONAL | ANY_BUTTON, 0]),
        6 => (None, [15, OPTIONAL | ANY_BUTTON, 0]),
        _ => return false,
    };
    (guid, words) == expected
}

/// DIDATAFORMAT の六つの語が、オブジェクトを一つだけ持つ相対の軸の形式の頭か。
///
/// # 契約
/// - 後: 構造体の大きさと DIDF_RELAXIS が `c_dfDIMouse` と同じで、オブジェクトが一つなら真 (データの大きさは [`single`] が見る) @kani(dinput_single_axis)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[flux_rs::spec(fn([u32; 6]) -> bool)]
pub(super) const fn is_single(words: [u32; 6]) -> bool {
    let [size, object_size, flags, _data_size, count, _objects] = words;
    size == FORMAT_SIZE && object_size == OBJECT_SIZE && flags == DIDF_RELAXIS && count == 1
}

/// オブジェクトを一つだけ持つ形式の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Single {
    /// 据えられる形。
    Set(Layout),
    /// DIERR_INVALIDPARAM。
    Invalid,
    /// Windows で測っていない。
    Unmeasured,
}

/// マウスに据える、`data_size` バイトの状態にオブジェクト (種類の GUID と、dwOfs・dwType・dwFlags) を一つだけ持つ形式の答え。
///
/// # 契約
/// - 拒む: 向きの旗のあるオブジェクト、軸とキーの他の GUID、軸でもボタンでもない種類、測っていない置き場なら `Unmeasured`
/// - 後: 置き場がデータの外なら `Invalid`。X・Y・Z の軸は 4 バイトの全体か 8 バイトの後ろの半分に置く。マウスに無いオブジェクト (キー、軸の GUID のボタン) は、無くてもよい印 (DIDFT_OPTIONAL) が無ければ `Invalid` @test(sake::guests dinputwheel::the_default_host_matches_windows) @kani(dinput_single_axis)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, Option<[u8; 16]>, [u32; 3]) -> Single)]
pub(super) fn single(data_size: u32, guid: Option<[u8; 16]>, words: [u32; 3]) -> Single {
    let [offset, kind, flags] = words;
    let [x, y, z] = AXES;
    let axis = match guid {
        Some(guid) if guid == x => Some(Axis::X),
        Some(guid) if guid == y => Some(Axis::Y),
        Some(guid) if guid == z => Some(Axis::Wheel),
        Some(guid) if guid == KEY => None,
        Some(_) | None => return Single::Unmeasured,
    };
    let (optional, kind) = (kind & OPTIONAL != 0, kind & !OPTIONAL);
    if flags != 0 || (kind != ANY_AXIS && kind != ANY_BUTTON) || (axis.is_none() && kind == ANY_AXIS) {
        return Single::Unmeasured;
    }
    let place = match (offset, data_size) {
        (0, 4) => Place::Whole,
        (4, 8) => Place::Late,
        _ if offset.checked_add(4).is_none_or(|end| end > data_size) => return Single::Invalid,
        _ => return Single::Unmeasured,
    };
    if kind == ANY_AXIS {
        return axis.map_or(Single::Unmeasured, |axis| Single::Set(Layout::Axis(axis, place)));
    }
    if !optional {
        return Single::Invalid;
    }
    match (axis, place) {
        (None, Place::Whole) => Single::Set(Layout::Nothing),
        (Some(_) | None, _) => Single::Unmeasured,
    }
}

/// 動きとボタンの DIMOUSESTATE。
///
/// # 契約
/// - 後: 右・下・前の回転の動きの 4 バイトずつ、左・右・中のボタン、四つ目のボタンの 0 @test(sake::guests dinput5::the_default_host_matches_windows) @kani(dinput_mouse_state)
///
/// 篩型で絞らない: 動きとボタンはどの値でも (並べるだけ)
#[flux_rs::spec(fn(Travel, [u8; 3]) -> [u8; 16])]
#[must_use]
pub(super) const fn state(moved: Travel, buttons: [u8; 3]) -> [u8; 16] {
    let [x0, x1, x2, x3] = moved.x.to_le_bytes();
    let [y0, y1, y2, y3] = moved.y.to_le_bytes();
    let [z0, z1, z2, z3] = moved.wheel.to_le_bytes();
    let [left, right, middle] = buttons;
    [x0, x1, x2, x3, y0, y1, y2, y3, z0, z1, z2, z3, left, right, middle, 0]
}

/// 8 バイトの状態の後ろの半分に置いた、軸の量 `moved`。
///
/// # 契約
/// - 後: 前の 4 バイトは 0、後ろの 4 バイトは `moved` @test(sake::guests dinputwheel::the_default_host_matches_windows) @kani(dinput_single_axis)
///
/// 篩型で絞らない: 量はどの値でも (並べるだけ)
#[flux_rs::spec(fn(i32) -> [u8; 8])]
pub(super) const fn late(moved: i32) -> [u8; 8] {
    let [b0, b1, b2, b3] = moved.to_le_bytes();
    [0, 0, 0, 0, b0, b1, b2, b3]
}

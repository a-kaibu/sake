//! データの形式と状態の並べ方の証明。

use crate::dinput::keyboard::{Header, header, is_key};
use crate::dinput::layout::{Axis, Layout, Place};
use crate::dinput::mouse::{Single, is_mouse, is_part, is_single, late, single, state};

/// 頭の六つの語とオブジェクトの三つの語の全ての値: 受けるのは `c_dfDIKeyboard` の形だけ。
#[kani::proof]
#[kani::unwind(1)]
fn dinput_keyboard_format() {
    let words: [u32; 6] = kani::any();
    let [size, object_size, flags, data_size, count, objects] = words;
    let expected = if size != 24 || data_size & 3 != 0 {
        Header::Invalid
    } else if (object_size, flags, data_size, count) == (16, 2, 256, 256) {
        Header::Keyboard(objects)
    } else {
        Header::Unmeasured
    };
    assert_eq!(header(words), expected);
    let index: u8 = kani::any();
    let object: [u32; 3] = kani::any();
    let [low, middle, high, top] = object[1].to_le_bytes();
    let button = (low, middle, high, top) == (0x0C, index, 0, 0x80);
    assert_eq!(is_key(index, object), object[0] == u32::from(index) && button && object[2] == 0);
}

/// 頭の六つの語・オブジェクトの GUID と三つの語の全ての値: 受けるのは `c_dfDIMouse` の形だけ。GUID の参照は一つの 128 ビットの値で書く。
#[kani::proof]
#[kani::unwind(17)]
fn dinput_mouse_format() {
    let words: [u32; 6] = kani::any();
    let [size, object_size, flags, data_size, count, _] = words;
    assert_eq!(is_mouse(words), (size, object_size, flags, data_size, count) == (24, 16, 2, 16, 7));
    let index: u32 = kani::any();
    let guid: Option<[u8; 16]> = kani::any();
    let object: [u32; 3] = kani::any();
    let [offset, kind, zero] = object;
    let place = match index {
        0..=2 => offset == index * 4 && guid.map(u128::from_be_bytes) == Some(0xE002_6DA3_F3C9_CF11_BFC7_4445_5354_0000 + (u128::from(index) << 120)),
        3..=6 => offset == index + 9 && guid.is_none(),
        _ => false,
    };
    let expected_kind = match index {
        0 | 1 => 0x00FF_FF03,
        2 => 0x80FF_FF03,
        3 | 4 => 0x00FF_FF0C,
        _ => 0x80FF_FF0C,
    };
    assert_eq!(is_part(index, guid, object), place && kind == expected_kind && zero == 0);
}

/// 動きとボタンの全ての値: 状態は三つの軸の語と、左・右・中と 0 の四つのバイト。参照は一つの 128 ビットの値で書く。
#[kani::proof]
#[kani::unwind(4)]
fn dinput_mouse_state() {
    let moved: [i32; 3] = kani::any();
    let buttons: [u8; 3] = kani::any();
    let [x, y, wheel] = moved;
    let axis = |value: i32| u128::from(u32::from_le_bytes(value.to_le_bytes()));
    let [left, right, middle] = buttons.map(u128::from);
    let expected = axis(x) | axis(y) << 32 | axis(wheel) << 64 | left << 96 | right << 104 | middle << 112;
    assert_eq!(u128::from_le_bytes(state(moved, buttons)), expected);
}

/// 一つだけのオブジェクトの形式の、データの大きさ・GUID・三つの語の全ての値: 据わるのはデータに収まる軸か、無くてもよいキーだけで、
/// 軸の量は形の大きさの最後の 4 バイトに置かれる。
#[kani::proof]
#[kani::unwind(17)]
fn dinput_single_axis() {
    let words: [u32; 6] = kani::any();
    let [size, object_size, flags, _, count, _] = words;
    assert_eq!(is_single(words), (size, object_size, flags, count) == (24, 16, 2, 1));
    let data_size: u32 = kani::any();
    let guid: Option<[u8; 16]> = kani::any();
    let object: [u32; 3] = kani::any();
    let [offset, kind, _] = object;
    let number = guid.map(|guid| u128::from_be_bytes(guid).wrapping_sub(0xE002_6DA3_F3C9_CF11_BFC7_4445_5354_0000));
    let moved: [i32; 3] = kani::any();
    match single(data_size, guid, object) {
        Single::Set(layout) => {
            assert!(offset + 4 == data_size && layout.size() == data_size && object[2] == 0);
            match layout {
                Layout::Axis(axis, place) => {
                    let (which, amount) = match axis {
                        Axis::X => (0, moved[0]),
                        Axis::Y => (1, moved[1]),
                        Axis::Wheel => (2, moved[2]),
                    };
                    assert!(number == Some(which << 120) && kind & 0x7FFF_FFFF == 0x00FF_FF03);
                    assert_eq!(axis.of(moved), amount);
                    assert_eq!(place == Place::Late, data_size == 8);
                    assert_eq!(u64::from_le_bytes(late(amount)), u64::from(u32::from_le_bytes(amount.to_le_bytes())) << 32);
                }
                Layout::Nothing => assert!(kind == 0x80FF_FF0C),
                Layout::Keyboard | Layout::Mouse => panic!("一つの軸の形式でない"),
            }
        }
        Single::Invalid => assert!(u64::from(offset) + 4 > u64::from(data_size) || kind == 0x00FF_FF0C),
        Single::Unmeasured => {}
    }
}

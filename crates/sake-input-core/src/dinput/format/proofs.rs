//! データの形式と状態の並べ方の証明。

use crate::dinput::keyboard::{Header, Sizes, header, is_key};
use crate::dinput::layout::Moves;
use crate::dinput::mouse::{is_mouse, is_part, state};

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
    assert_eq!(header(words, Sizes::NARROW), expected);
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
    assert_eq!(is_mouse(words, Sizes::NARROW), (size, object_size, flags, data_size, count) == (24, 16, 2, 16, 7));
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
    assert_eq!(u128::from_le_bytes(state(Moves { x, y, wheel }, buttons)), expected);
}

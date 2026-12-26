//! キーの文字、走査コード、名前の符号、キーの状態の書き込みの、任意の値についての証明。

use sake_input_core::key::Vk;

use super::{Keys, set_byte, us_char};
use crate::layout::{name_index, unprefixed};

/// guest/keyboard.golden の A と空白の例を英字全体へ広げた ASCII の規則。
/// Ctrl は下位 5 ビット、大小文字は 0x20 の差。Ctrl と Shift の空白は文字にならない。各修飾の無関係なビットも任意。
#[kani::proof]
#[kani::unwind(14)]
fn user_us_letters_and_space() {
    let code: u8 = kani::any();
    kani::assume(code == b' ' || code.is_ascii_uppercase());
    let [shift, ctrl, alt, caps]: [u8; 4] = kani::any();
    let mut bytes = [0u8; 256];
    bytes[0x10] = shift;
    bytes[0x11] = ctrl;
    bytes[0x12] = alt;
    bytes[0x14] = caps;
    let expected = if ctrl >= 128 && (alt >= 128 || code == b' ' && shift >= 128) {
        None
    } else if code == b' ' {
        Some(b' ')
    } else if ctrl >= 128 {
        Some(code & 0x1f)
    } else {
        let lower = matches!((shift >= 128, caps % 2), (false, 0) | (true, 1));
        Some(if lower { code | 0x20 } else { code })
    };
    assert_eq!(us_char(Vk(code), &Keys::from_bytes(bytes)), expected);
}

/// 前置きの無い走査コード: 任意の走査コードで、前置き E1 だけが 0 になり、他は下位のバイト。
#[kani::proof]
#[kani::unwind(1)]
fn user_key_scan_prefixes() {
    let scan: u16 = kani::any();
    let wanted = if scan / 256 == 0xE1 { 0 } else { u32::from(scan % 256) };
    assert_eq!(unprefixed(scan), wanted);
}

/// GetKeyNameText のキー: 任意の lParam で、走査コード・拡張キー・左右の印の他のビットは答えを変えず、左右を区別しない印は
/// 右の三つのキーだけを左のものにする。
#[kani::proof]
#[kani::unwind(1)]
fn user_key_name_index() {
    let key: u32 = kani::any();
    let plain = (key >> 16) & 0x1FF;
    let either = key & 0x0200_0000 != 0;
    let wanted = match plain {
        0x036 if either => 0x02A,
        0x11D if either => 0x01D,
        0x138 if either => 0x038,
        other => other,
    };
    assert_eq!(u32::from(name_index(key)), wanted);
}

/// SetKeyboardState: 任意の番号の任意のバイトは、押した印と切り替えの印だけが残る。
#[kani::proof]
#[kani::unwind(258)]
fn user_set_keyboard_state_bits() {
    let mut bytes = [0u8; 256];
    let (at, byte): (u8, u8) = (kani::any(), kani::any());
    bytes[usize::from(at)] = byte;
    let kept = Keys::set_from(bytes).bytes();
    let seen: u8 = kani::any();
    let expected = if seen == at { byte & 0x81 } else { 0 };
    assert_eq!(kept[usize::from(seen)], expected);
    assert_eq!(set_byte(byte), byte & 0x81);
}

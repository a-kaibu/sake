//! キーボードの配列の、任意の値についての性質。

use sake_input_core::key::Vk;
use sake_winapi::args::{ScanCode, VirtualKey};

use crate::keys;

/// GetKeyNameText の切り方: 任意の大きさと 4 文字までの名前で、切った名前は初めの部分で、終わりの 0 と合わせて大きさに入り、
/// 全体が入るときは切らない。
#[kani::proof]
#[kani::unwind(6)]
fn user_key_name_fits() {
    let name: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 4);
    let room: u32 = kani::any();
    let got = super::fitting(&name[..len], room);
    assert_eq!(got, &name[..got.len()]);
    assert!(room == 0 || got.len() < room as usize);
    assert_eq!(got.len() == len, len == 0 || len < room as usize);
}

/// ToUnicode の引数の見ないビット: 任意の仮想キーと走査コードで、離した印があれば文字にならず、下位の語が VK_PACKET なら
/// 走査コードの下位のバイトが 0 のときだけ文字 0、他は仮想キーの下位のバイトだけで決まる。
#[kani::proof]
#[kani::unwind(14)]
fn user_typed_ignored_bits() {
    let [vk, scan]: [u32; 2] = kani::any();
    let keys = keys::Keys::default();
    let got = super::typed(VirtualKey(vk), ScanCode(scan), &keys);
    let wanted = if scan & 0x8000 != 0 {
        None
    } else if vk % 0x1_0000 == 0xE7 {
        (scan % 256 == 0).then_some(0)
    } else {
        keys::us_char(Vk((vk % 256) as u8), &keys)
    };
    assert_eq!(got, wanted);
}

/// VkKeyScan: 任意の字で、答えのキーを答えの修飾 (Shift・Ctrl) で押せばその字に戻る (0xF000 と打てない字の他)。A の 0x80
/// 以上のバイトは打てず、他は W と同じ。
#[kani::proof]
#[kani::unwind(14)]
fn user_typed_chars_come_back() {
    use super::{scan_of, scan_of_byte};
    let unit: u16 = kani::any();
    let answer = scan_of(unit);
    if answer != u32::MAX && unit != 0xF000 {
        let [vk, state, high, top] = answer.to_le_bytes();
        assert_eq!([high, top], [0, 0]);
        let mut bytes = [0u8; 256];
        bytes[0x10] = (state & 1) << 7;
        bytes[0x11] = (state & 2) << 6;
        assert_eq!(keys::us_char(Vk(vk), &keys::Keys::from_bytes(bytes)).map(u16::from), Some(unit));
    }
    let [byte, high] = unit.to_le_bytes();
    if high == 0 {
        assert_eq!(scan_of_byte(byte), if byte < 0x80 { answer } else { u32::MAX });
    }
}

/// GetKeyboardLayoutList: 任意の数で、入れ物が無ければ数だけを返し、あれば正の数のときだけ書く。
#[kani::proof]
#[kani::unwind(1)]
fn user_layout_listing() {
    use super::{Listing, listing};
    let count: i32 = kani::any();
    let room: bool = kani::any();
    let got = listing(count.cast_unsigned(), room);
    assert_eq!(got == Listing::Counted, !room);
    assert_eq!(got == Listing::Written, room && count > 0);
    assert_eq!(got == Listing::Unmeasured, room && count < -1);
}

/// ActivateKeyboardLayout: 任意の相手で、米国の配列・0x0409・HKL_PREV (0)・HKL_NEXT (1) だけが米国の配列を返し、他は 0。
#[kani::proof]
#[kani::unwind(6)]
fn user_layout_switch() {
    let hkl: u32 = kani::any();
    let known = hkl < 2 || hkl == 0x0409 || hkl == 0x0409_0409;
    assert_eq!(super::switched(hkl), if known { 0x0409_0409 } else { 0 });
}

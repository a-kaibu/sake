//! キーボードの配列の規則: 米国の配列の HKL と名前、キーの状態と仮想キーから文字への変換、キーの名前、配列の一覧と切り替え。
//!
//! 配列は米国の配列 (kbdus、HKL 0x04090409、名前 "00000409") の一つだけで、全てのスレッドが使う。
//! 文字は [`crate::keys::us_char`]、走査コードは [`crate::layout`] (guest/keyboard.golden・guest/keynames.golden)。
//! A と W、Ex の有り無しは同じ答え。
//!
//! 仮想キーは下位のバイトだけ、走査コードは離した印 (0x8000) だけを見る (guest/keypacket.golden)。VK_PACKET だけは仮想キーの
//! 下位の語が 0xE7 で走査コードの下位のバイトが 0 のときに文字 0 になり、他の走査コードでは文字にならない。
//!
//! Windows 実機 (guest/keynames.golden、米国の配列だけの CI) で測った規則:
//! - VkKeyScan は表 ([`typed_by`]) の答え (下位のバイトが仮想キー、上位のバイトが修飾)。打てない字は 0xFFFF。A の 0x80 以上の
//!   バイトは打てない。最後のエラーは変えない。
//! - GetKeyNameText は表 ([`crate::layout::key_name`]) の名前を大きさ - 1 文字で切り、0 で終えて文字の数を返す。名前が無ければ
//!   0。A は名前が無くても大きさが 0 でも終わりの 0 を書き、W はどちらでも何も書かない。負の大きさは 0 で失敗し、W は
//!   ERROR_NOACCESS、A は -1 が ERROR_NOT_ENOUGH_MEMORY (何も書かない)、0x80000000 が ERROR_NOACCESS (終わりの 0 は書く)。
//! - 配列の一覧は米国の配列の一つ。入れ物が NULL なら数だけを返す。入れ物があって数が 0 なら ERROR_NOACCESS、-1 なら
//!   ERROR_NOT_ENOUGH_MEMORY で、何も書かずに 0。
//! - 切り替えは、米国の配列 (HKL でも言語の番号 0x0409 でも) と HKL_PREV・HKL_NEXT なら前の配列 (米国の配列) を返し、入れていない
//!   配列なら 0 を返す。最後のエラーは変えず、焦点のあるウィンドウにもメッセージは届かない。

pub mod calls;
pub mod names;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;

use sake_input_core::key::Vk;
use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_winapi::args::{ScanCode, VirtualKey};
use sake_winapi::error::WinError;

use crate::keys::{Keys, VK_PACKET, us_char};
use crate::layout::typed_by;

/// 米国の配列の HKL。
pub const HKL_US: u32 = 0x0409_0409;

/// 米国の配列の名前 (0 で終わる)。
pub const NAME_US: &[u8; 9] = b"00000409\0";
/// [`NAME_US`] の UTF-16 (終端込み)。
pub const NAME_US_WIDE: &[u8; 18] = b"0\x000\x000\x000\x000\x004\x000\x009\x00\x00\x00";

/// LoadKeyboardLayoutA の扱う印 (KLF_ACTIVATE・KLF_SUBSTITUTE_OK・KLF_NOTELLSHELL)。
pub const KLF_KNOWN: u32 = 0x0001 | 0x0002 | 0x0080;

/// 走査コードの、キーを離した印。
const KEY_UP: u32 = 0x8000;
/// 打てない字の VkKeyScan の答え (SHORT の -1 を符号拡張した 32 ビット)。
const NOT_TYPED: u32 = 0xFFFF_FFFF;
/// 負の数の -1。
const MINUS_ONE: u32 = 0xFFFF_FFFF;
/// 切り替えの相手の HKL_PREV・HKL_NEXT・米国の言語の番号・米国の配列。
const US_NAMES: [u32; 4] = [0, 1, 0x0409, HKL_US];
/// 待ち行列の無いスレッドの GetKeyboardState の切り替えの印 (Windows 実機: VK_RBUTTON と
/// 0xF0・0xF3・0xF6・0xFB の切り替えの印が立っている)。
const QUEUELESS: [u8; 5] = [0x02, 0xF0, 0xF3, 0xF6, 0xFB];

/// 入力の言語 (配列の下の語の、米国の英語 0x0409)。クリップボードの CF_LOCALE に入る。
pub const LANGUAGE: u32 = HKL_US & 0xFFFF;

/// 待ち行列の無いスレッドのキーの状態。
///
/// # 契約
/// - 後: [`QUEUELESS`] の仮想キーだけ切り替えの印 (1)、他は 0 の 256 バイト @test(a_thread_without_a_queue_has_five_toggles)
#[must_use]
pub fn queueless() -> [u8; 256] {
    let mut bytes = [0; 256];
    for vk in QUEUELESS {
        if let Some(byte) = bytes.get_mut(usize::from(vk)) {
            *byte = 1;
        }
    }
    bytes
}

/// 仮想キー `vk` と走査コード `scan` を、キーの状態 `keys` で文字にする。
///
/// # 契約
/// - 拒む: 離したキー (走査コードの 0x8000)、文字の無いキーなら `None`
/// - 後: 仮想キーの下位の語が VK_PACKET なら、走査コードの下位のバイトが 0 のときだけ文字 0。他は仮想キーの下位のバイトの米国の配列の文字 @test(sake::guests keypacket::the_default_host_matches_windows) @kani(user_typed_ignored_bits)
#[must_use]
pub fn typed(vk: VirtualKey, scan: ScanCode, keys: &Keys) -> Option<u8> {
    let ([vk, middle, _, _], [scan_code, _, _, _]) = (vk.0.to_le_bytes(), scan.0.to_le_bytes());
    let scan = scan.0;
    if scan & KEY_UP != 0 {
        return None;
    }
    if middle == 0 && vk == VK_PACKET.0 {
        return if scan_code == 0 { Some(0) } else { None };
    }
    us_char(Vk(vk), keys)
}

/// 字 `unit` を打つキーの答え。
///
/// # 契約
/// - 後: 打てる字なら仮想キーと修飾、打てない字なら -1 @kani(user_typed_chars_come_back) @test(sake::guests keynames::the_default_host_matches_windows)
#[must_use]
pub fn scan_of(unit: u16) -> u32 {
    typed_by(unit).map(u32::from).absent(Absent::NotFound, NOT_TYPED)
}

/// 一バイトの字 `byte` を打つキーの答え。
///
/// # 契約
/// - 後: ASCII なら [`scan_of`]、他は -1 @kani(user_typed_chars_come_back) @test(sake::guests keynames::the_default_host_matches_windows)
#[must_use]
pub fn scan_of_byte(byte: u8) -> u32 {
    if byte.is_ascii() { scan_of(u16::from(byte)) } else { NOT_TYPED }
}

/// 名前 `name` のうち、大きさ `room` (終わりの 0 を含む) に入る初めの部分。
///
/// # 契約
/// - 後: `room` - 1 文字までの初めの部分 (`room` が 0 なら空) @kani(user_key_name_fits)
#[must_use]
pub fn fitting(name: &[u8], room: u32) -> &[u8] {
    let room = usize::clamped(room.saturating_sub(1));
    name.get(..room).absent(Absent::PastEnd, name)
}

/// GetKeyboardLayoutList がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listing {
    /// 数だけを返す。
    Counted,
    /// 配列を一つ書いて数を返す。
    Written,
    /// 何も書かずに失敗する。
    Refused(WinError),
    /// 測っていない負の数。
    Unmeasured,
}

/// 入れ物の数 `count` と、入れ物があるか `room` での GetKeyboardLayoutList のすること。
///
/// # 契約
/// - 後: 入れ物が無ければ数だけ、数が正なら一つ書く、0 と -1 は失敗、他の負の数は測っていない @kani(user_layout_listing) @test(sake::guests keynames::the_default_host_matches_windows)
#[must_use]
pub const fn listing(count: u32, room: bool) -> Listing {
    match count {
        _ if !room => Listing::Counted,
        0 => Listing::Refused(WinError::KEYBOARD_ROOM),
        MINUS_ONE => Listing::Refused(WinError::NOT_ENOUGH_MEMORY),
        _ if count.cast_signed() < 0 => Listing::Unmeasured,
        _ => Listing::Written,
    }
}

/// 切り替えの相手 `hkl` への ActivateKeyboardLayout の答え。
///
/// # 契約
/// - 後: 米国の配列・その言語の番号・HKL_PREV・HKL_NEXT なら前の配列 (米国の配列)、入れていない配列なら 0 @kani(user_layout_switch) @test(sake::guests keynames::the_default_host_matches_windows)
#[must_use]
pub fn switched(hkl: u32) -> u32 {
    if US_NAMES.contains(&hkl) { HKL_US } else { 0 }
}

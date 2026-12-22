//! 米国の配列 (kbdus) の仮想キーと走査コードの対応 (MapVirtualKey)、字を打つキー (VkKeyScan)、キーの名前 (GetKeyNameText)。
//!
//! 表は Windows 実機で測った出力 guest/keynames.golden から build.rs が作る (build/keys.rs)。走査コードの表は前置き
//! (E0・E1) つきの走査コードから左右を区別する仮想キーへ引き、左右を区別しない答えは左右を区別しないものに直す。
//! テンキーの走査コードは NumLock を切ったときの移動のキー。仮想キーの表は前置きつきの走査コードへ引き、前置きの無い答えは
//! 下位のバイト (Pause の E1 1D だけは 0)。

use super::input::keys::{sides, us_char, Keys};
use crate::host::{Scan, Vk};

include!(concat!(env!("OUT_DIR"), "/keys_table.rs"));

/// MapVirtualKey の対応の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mapping {
    /// 仮想キーから走査コード (MAPVK_VK_TO_VSC)。
    VkToScan,
    /// 走査コードから左右を区別しない仮想キー (MAPVK_VSC_TO_VK)。
    ScanToVk,
    /// 仮想キーから Shift の無い文字 (MAPVK_VK_TO_CHAR)。
    VkToChar,
    /// 走査コードから左右を区別する仮想キー (MAPVK_VSC_TO_VK_EX)。
    ScanToVkEx,
    /// 仮想キーから前置きつきの走査コード (MAPVK_VK_TO_VSC_EX)。
    VkToScanEx,
}

impl Mapping {
    /// uMapType の値から。
    ///
    /// # 契約
    /// - 拒む: 0 から 4 でなければ `None` (実機は ERROR_INVALID_PARAMETER で失敗する)
    /// - 後: 種類 @test(sake::guests keyboard::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u32) -> Option<Mapping>)]
    pub const fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Mapping::VkToScan),
            1 => Some(Mapping::ScanToVk),
            2 => Some(Mapping::VkToChar),
            3 => Some(Mapping::ScanToVkEx),
            4 => Some(Mapping::VkToScanEx),
            _ => None,
        }
    }
}

/// Pause の走査コードの前置き。
const PAUSE_PREFIX: u8 = 0xE1;
/// GetKeyNameText の lParam の、拡張キーの印。
const NAME_EXTENDED: u32 = 1 << 24;
/// GetKeyNameText の lParam の、左右を区別しない印。
const NAME_EITHER_SIDE: u32 = 1 << 25;

/// 符号の順の表 `table` で、符号 `code` の値。
///
/// # 契約
/// - 前: `table` は符号の小さい順 (build/keys.rs が確かめる) @caller
/// - 拒む: 表に無ければ `None`
/// - 後: 符号の値 @test(sake::guests keynames::the_default_host_matches_windows)
///
/// 篩型で絞らない: 符号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[(u16, u16)], u32) -> Option<u16>)]
fn look(table: &[(u16, u16)], code: u32) -> Option<u16> {
    let code = u16::try_from(code).ok()?;
    let index = table.binary_search_by_key(&code, |&(key, _)| key).ok()?;
    table.get(index).map(|&(_, value)| value)
}

/// 米国の配列の対応。
///
/// # 契約
/// - 拒む: 仮想キーから文字への対応で文字が無ければ `None` (実機は ERROR_INVALID_PARAMETER で失敗する)
/// - 後: 仮想キーの走査コード (前置きを付けるか)、走査コードの仮想キー (左右を区別するか)、仮想キーの Shift の無い文字 (英字は大文字)。文字の他は、対応が無ければ 0 @test(sake::guests keyboard::the_default_host_matches_windows) @test(sake::guests keynames::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, Mapping) -> Option<u32>)]
pub fn map(code: u32, mapping: Mapping) -> Option<u32> {
    match mapping {
        Mapping::VkToScan => Some(look(&KEY_SCANS, code).map_or(0, unprefixed)),
        Mapping::VkToScanEx => Some(look(&KEY_SCANS, code).map_or(0, u32::from)),
        Mapping::ScanToVkEx => Some(look(&SCAN_KEYS, code).map_or(0, u32::from)),
        Mapping::ScanToVk => Some(look(&SCAN_KEYS, code).map_or(0, either_side)),
        Mapping::VkToChar => plain_char(code).map(u32::from),
    }
}

/// 前置きつきの走査コードの、前置きの無い走査コード。
///
/// # 契約
/// - 後: 下位のバイト。前置きが E1 (Pause) なら 0 @kani(user_key_scan_prefixes)
///
/// 篩型で絞らない: 語はどの値でも (バイトを取り出すだけ)
#[flux_rs::spec(fn(u16) -> u32)]
pub(super) fn unprefixed(scan: u16) -> u32 {
    let [low, prefix] = scan.to_le_bytes();
    if prefix == PAUSE_PREFIX { 0 } else { u32::from(low) }
}

/// 左右を区別する仮想キーの、左右を区別しない仮想キー。
///
/// # 契約
/// - 後: 左右の Shift・Ctrl・Alt は区別しない仮想キー、他はそのまま @test(sake::guests keynames::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (写すだけ)
#[flux_rs::spec(fn(u16) -> u32)]
fn either_side(vk: u16) -> u32 {
    let [vk, _] = vk.to_le_bytes();
    u32::from(sides(Vk(vk), Scan { code: 0, extended: false }).0.0)
}

/// 仮想キー `code` の Shift の無い文字 (英字は大文字)。
///
/// # 契約
/// - 拒む: 256 以上の仮想キーか、文字の無いキーなら `None`
/// - 後: 文字 @test(sake::guests keynames::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<u8>)]
fn plain_char(code: u32) -> Option<u8> {
    let code = u8::try_from(code).ok()?;
    Some(us_char(Vk(code), &Keys::default())?.to_ascii_uppercase())
}

/// 字 `unit` を打つ仮想キー (下位のバイト) と修飾 (上位のバイト。1 Shift・2 Ctrl)。
///
/// # 契約
/// - 拒む: 打てない字なら `None`
/// - 後: 測った VkKeyScanW の答え。その修飾を押したキーは [`us_char`] でその字になる (0xF000 の他) @test(sake::guests keynames::the_default_host_matches_windows) @test(sake win::user32::layout::tests::every_typed_char_comes_back)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u16) -> Option<u16>)]
pub(super) fn typed_by(unit: u16) -> Option<u16> {
    look(&CHAR_KEYS, u32::from(unit))
}

/// GetKeyNameText の lParam の、名前の表の符号 (拡張キーは 0x100 を足した走査コード)。
///
/// # 契約
/// - 後: 左右を区別しない印があれば、右の Shift・Ctrl・Alt を左のものにする。走査コード・拡張キー・左右の印の他のビットは見ない @kani(user_key_name_index)
///
/// 篩型で絞らない: 語はどの値でも (ビットを取り出すだけ)
#[flux_rs::spec(fn(u32) -> u16)]
pub(super) const fn name_index(lparam: u32) -> u16 {
    let [_, _, scan, _] = lparam.to_le_bytes();
    let extended = lparam & NAME_EXTENDED != 0;
    let (scan, extended) = match (scan, extended) {
        (0x36, false) if lparam & NAME_EITHER_SIDE != 0 => (0x2A, false),
        (0x1D | 0x38, true) if lparam & NAME_EITHER_SIDE != 0 => (scan, false),
        found => found,
    };
    u16::from_le_bytes([scan, if extended { 1 } else { 0 }])
}

/// GetKeyNameText の lParam のキーの名前 (ASCII)。
///
/// # 契約
/// - 拒む: 名前の無いキーなら `None`
/// - 後: 測った名前 @test(sake::guests keynames::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<&str>)]
pub(super) fn key_name(lparam: u32) -> Option<&'static str> {
    let wanted = name_index(lparam);
    let index = KEY_NAMES.binary_search_by_key(&wanted, |&(key, _)| key).ok()?;
    KEY_NAMES.get(index).map(|&(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::{CHAR_KEYS, Keys, us_char};
    use crate::host::Vk;

    /// 測った VkKeyScanW の全ての答えは、その修飾を押して打てばその字に戻る (WCH_NONE の 0xF000 の他)。
    #[test]
    fn every_typed_char_comes_back() {
        let mut checked = 0usize;
        for &(unit, answer) in &CHAR_KEYS {
            let [vk, state] = answer.to_le_bytes();
            let mut bytes = [0u8; 256];
            bytes[0x10] = (state & 1) << 7;
            bytes[0x11] = (state & 2) << 6;
            if unit != 0xF000 {
                assert_eq!(us_char(Vk(vk), &Keys::from_bytes(bytes)).map(u16::from), Some(unit), "{unit:#06x}");
                checked = checked.saturating_add(1);
            }
        }
        assert_eq!(checked, 128);
    }
}

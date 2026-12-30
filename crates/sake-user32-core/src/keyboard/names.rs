//! VkKeyScanA・VkKeyScanW・VkKeyScanExA・VkKeyScanExW、GetKeyNameTextA・GetKeyNameTextW、GetKeyboardLayoutList・
//! ActivateKeyboardLayout。

#[cfg(test)]
mod tests;

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_winapi::args::{DataLength, Flags, Hkl, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Ptr, Va};
use sake_winapi::step::{Answer, Halt};

use super::calls::{Keyboard, put, refused, us_layout};
use super::{HKL_US, Listing, fitting, listing, scan_of, scan_of_byte, switched};
use crate::cases::User32Case;
use crate::layout::key_name;

/// GetKeyNameTextA の測った最大の大きさ (これより大きい一時の入れ物が取れるかは、空いているメモリによる)。
const NAME_ROOM_LIMIT: u32 = 1 << 20;
/// GetKeyNameTextA が、一時の入れ物の大きさ (2 倍) のあふれで 0 バイトを取り、名前を読めずに終わりの 0 を書く大きさ。
const NAME_ROOM_WRAPS: u32 = 0x8000_0000;
/// ActivateKeyboardLayout の測った印 (KLF_REORDER・KLF_SETFORPROCESS・KLF_RESET)。
const ACTIVATE_FLAGS: [u32; 4] = [0, 0x8, 0x100, 0x4000_0000];

/// VkKeyScanA (引数は char で、上位のバイトは呼ぶ側の残りなので読まない)。
///
/// # 契約
/// - 後: 下位のバイトの字を打つキー @test(sake::guests keynames::the_default_host_matches_windows) @test(a_letter_scans_back_to_its_key)
pub fn vk_key_scan_a(_: Keyboard<'_>, (text,): (Number,)) -> Result<Answer, Halt> {
    let [byte, ..] = text.0.to_le_bytes();
    Ok(Answer::new(scan_of_byte(byte)))
}

/// VkKeyScanW (引数は WCHAR で、上位の語は呼ぶ側の残りなので読まない)。
///
/// # 契約
/// - 後: 下位の語の字を打つキー @test(sake::guests keynames::the_default_host_matches_windows) @test(a_letter_scans_back_to_its_key)
pub fn vk_key_scan_w(_: Keyboard<'_>, (text,): (Number,)) -> Result<Answer, Halt> {
    let [low, high, ..] = text.0.to_le_bytes();
    Ok(Answer::new(scan_of(u16::from_le_bytes([low, high]))))
}

/// VkKeyScanExA。
///
/// # 契約
/// - 拒む: 米国の配列でない HKL は扱わない
/// - 後: [`vk_key_scan_a`] と同じ答え @test(sake::guests keynames::the_default_host_matches_windows) @test(a_letter_scans_back_to_its_key)
pub fn vk_key_scan_ex_a(state: Keyboard<'_>, (text, hkl): (Number, Hkl)) -> Result<Answer, Halt> {
    us_layout(hkl)?;
    vk_key_scan_a(state, (text,))
}

/// VkKeyScanExW。
///
/// # 契約
/// - 拒む: 米国の配列でない HKL は扱わない
/// - 後: [`vk_key_scan_w`] と同じ答え @test(sake::guests keynames::the_default_host_matches_windows) @test(a_letter_scans_back_to_its_key)
pub fn vk_key_scan_ex_w(state: Keyboard<'_>, (text, hkl): (Number, Hkl)) -> Result<Answer, Halt> {
    us_layout(hkl)?;
    vk_key_scan_w(state, (text,))
}

/// 書いた文字の数の答え。
fn written(count: usize) -> Answer {
    Answer::new(u32::clamped(count))
}

/// GetKeyNameTextA。
///
/// # 契約
/// - 拒む: -1 と 0x80000000 でない負の大きさか 1 MiB を超える大きさ、書けない場所は扱わない
/// - 後: 名前 (無ければ空) を大きさ - 1 文字で切って 0 で終え (大きさ 0 でも 0 を書く)、文字の数を返す。大きさ -1 は何も書かずに ERROR_NOT_ENOUGH_MEMORY、0x80000000 は空にして ERROR_NOACCESS で、どちらも 0 @test(sake::guests keynames::the_default_host_matches_windows) @test(a_key_name_is_cut_to_its_room)
pub fn key_name_a(mut state: Keyboard<'_>, (key, text, room): (Number, Va, DataLength)) -> Result<Answer, Halt> {
    match room.0 {
        u32::MAX => return Ok(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0)),
        NAME_ROOM_WRAPS => {
            put(&mut state.guest, text, &[0])?;
            return Ok(Answer::fail(WinError::KEYBOARD_ROOM, 0));
        }
        _ if room.0 > NAME_ROOM_LIMIT => return Err(refused(User32Case::KeyNameRoom)),
        _ => {}
    }
    let name = fitting(key_name(key.0).absent(Absent::NotFound, "").as_bytes(), room.0);
    let mut bytes = name.to_vec();
    bytes.push(0);
    put(&mut state.guest, text, &bytes)?;
    Ok(written(name.len()))
}

/// GetKeyNameTextW。
///
/// # 契約
/// - 拒む: 書けない場所は扱わない
/// - 後: 名前があって大きさが 0 でなければ、名前を大きさ - 1 文字で切って 0 で終え、文字の数を返す。名前が無いか大きさ 0 なら何も書かずに 0。負の大きさは何も書かずに ERROR_NOACCESS で 0 @test(sake::guests keynames::the_default_host_matches_windows) @test(a_key_name_is_cut_to_its_room)
pub fn key_name_w(mut state: Keyboard<'_>, (key, text, room): (Number, Va, DataLength)) -> Result<Answer, Halt> {
    if room.0.cast_signed() < 0 {
        return Ok(Answer::fail(WinError::KEYBOARD_ROOM, 0));
    }
    let Some(name) = key_name(key.0).filter(|_| room.0 != 0) else { return Ok(Answer::new(0)) };
    let name = fitting(name.as_bytes(), room.0);
    let bytes: Vec<u8> = name.iter().copied().chain([0]).flat_map(|unit| [unit, 0]).collect();
    put(&mut state.guest, text, &bytes)?;
    Ok(written(name.len()))
}

/// GetKeyboardLayoutList。
///
/// # 契約
/// - 拒む: 入れ物のある -1 でない負の数、書けない場所は扱わない
/// - 後: 配列の数 1。入れ物があれば米国の配列の HKL を一つ (呼んだプログラムの番地の幅で) 書く。入れ物があって数が 0 なら ERROR_NOACCESS、-1 なら ERROR_NOT_ENOUGH_MEMORY で、何も書かずに 0 @test(sake::guests keynames::the_default_host_matches_windows) @test(the_layout_list_has_one_entry)
pub fn layout_list(mut state: Keyboard<'_>, (count, list): (DataLength, Ptr)) -> Result<Answer, Halt> {
    let Some(list) = list.near() else { return Err(refused(User32Case::UnwritablePlace)) };
    match listing(count.0, list.get() != 0) {
        Listing::Counted => {}
        Listing::Written => {
            let mut entry = HKL_US.to_le_bytes().to_vec();
            entry.resize(if state.wide_program { 8 } else { 4 }, 0);
            put(&mut state.guest, list, &entry)?;
        }
        Listing::Refused(error) => return Ok(Answer::fail(error, 0)),
        Listing::Unmeasured => return Err(refused(User32Case::NegativeLayoutCount)),
    }
    Ok(Answer::new(1))
}

/// ActivateKeyboardLayout。
///
/// # 契約
/// - 拒む: 測っていない印は扱わない
/// - 後: 米国の配列・その言語の番号・HKL_PREV・HKL_NEXT なら前の配列 (米国の配列) の HKL、入れていない配列なら 0。最後のエラーは変えない @test(sake::guests keynames::the_default_host_matches_windows) @test(only_known_layouts_switch)
pub fn activate(_: Keyboard<'_>, (hkl, flags): (Hkl, Flags)) -> Result<Answer, Halt> {
    if !ACTIVATE_FLAGS.contains(&flags.0) {
        return Err(refused(User32Case::OtherLayoutFlags));
    }
    Ok(Answer::new(switched(hkl.0)))
}

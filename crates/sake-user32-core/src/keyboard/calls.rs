//! GetKeyboardLayout・GetKeyboardLayoutNameA・GetKeyboardState・MapVirtualKey・ToAscii・ToUnicode・GetKeyboardType と、
//! LoadKeyboardLayoutA・SetKeyboardState の引数の確かめ。

#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{DataLength, Flags, Hkl, Number, ScanCode, ThreadNumber, ValueType, VirtualKey};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::TRUE;

use super::{HKL_US, KLF_KNOWN, NAME_US, NAME_US_WIDE, queueless, typed};
use crate::cases::User32Case;
use crate::keys::Keys;
use crate::layout::{Mapping, map};

/// キーボードの関数の借りる状態。
pub struct Keyboard<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだスレッドの Windows のスレッドの番号 (無ければ `None`)。
    pub own: Option<u32>,
    /// 呼んだスレッドの待ち行列の同期のキーの状態 (待ち行列が無ければ `None`)。
    pub keys: Option<&'a Keys>,
    /// 呼んだプログラムが 64 ビットか (ハンドルの配列の一つの大きさ)。
    pub wide_program: bool,
}

/// ToUnicode の場所の長さの上限 (WCHAR の数)。
const UNICODE_LIMIT: u32 = 256;

/// GetKeyboardType の答え (種類 0・1・2 の順): 101・102 キーの機器 (4)、副種類 0、ファンクション
/// キー 12 個 (米国の配列の Windows 実機)。
const KEYBOARD_TYPE: [u32; 3] = [4, 0, 12];

/// 扱わない使い方の止まり方。
pub(super) fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// `at` へ書く。書けなければ扱わない。
pub(super) fn put(guest: &mut Guest<'_>, at: Va, bytes: &[u8]) -> Result<(), Halt> {
    let Ok(()) = guest.write(at, bytes).or_fault()? else { return Err(refused(User32Case::UnwritablePlace)) };
    Ok(())
}

/// 256 バイトのキーの状態を読む。
///
/// # 契約
/// - 拒む: 読めなければ扱わない
/// - 後: 読んだバイトそのまま @test(sake::guests kbstate::the_default_host_matches_windows) @test(the_keys_are_read_and_written_back)
pub fn read_state(guest: &mut Guest<'_>, at: Va) -> Result<[u8; 256], Halt> {
    let mut bytes = [0u8; 256];
    let Ok(()) = guest.read_into(at, &mut bytes).or_fault()? else { return Err(refused(User32Case::UnreadableKeyState)) };
    Ok(bytes)
}

/// 配列のハンドルを確かめる。
///
/// # 契約
/// - 拒む: 0 でも米国の配列の HKL でもなければ扱わない @test(only_the_us_layout_is_accepted)
pub fn us_layout(hkl: Hkl) -> Result<(), Halt> {
    if hkl.0 != 0 && hkl.0 != HKL_US {
        return Err(refused(User32Case::NonUsLayout));
    }
    Ok(())
}

/// LoadKeyboardLayoutA の引数を確かめて、米国の配列の HKL を返す。
///
/// # 契約
/// - 拒む: 米国の配列でない名前、読めない名前、KLF_ACTIVATE・KLF_SUBSTITUTE_OK・KLF_NOTELLSHELL 以外の印は扱わない
/// - 後: 米国の配列の HKL。最後のエラーを 0 にする (Windows 実機) @test(sake::guests keyboard::the_default_host_matches_windows) @test(only_the_us_layout_is_loaded)
pub fn load_layout(mut guest: Guest<'_>, (name, flags): (Va, Flags)) -> Result<Answer, Halt> {
    if flags.0 & !KLF_KNOWN != 0 {
        return Err(refused(User32Case::OtherLayoutFlags));
    }
    let Ok(text) = guest.c_string(name, NAME_US.len()).or_fault()? else { return Err(refused(User32Case::UnreadableName)) };
    if text.as_deref() != NAME_US.strip_suffix(b"\0") {
        return Err(refused(User32Case::NonUsLayoutName));
    }
    Ok(Answer::fail(WinError::SUCCESS, HKL_US))
}

/// GetKeyboardLayout。
///
/// # 契約
/// - 拒む: 呼んだスレッドでないスレッドの番号は扱わない
/// - 後: 0 か呼んだスレッドの番号なら米国の配列の HKL @test(sake::guests keyboard::the_default_host_matches_windows) @test(only_the_own_thread_has_a_layout)
pub fn layout(state: Keyboard<'_>, (thread,): (ThreadNumber,)) -> Result<Answer, Halt> {
    if thread.0 != 0 && state.own != Some(thread.0) {
        return Err(refused(User32Case::ForeignThreadId));
    }
    Ok(Answer::new(HKL_US))
}

/// GetKeyboardLayoutNameA。
///
/// # 契約
/// - 拒む: 書けない場所は扱わない
/// - 後: 米国の配列の名前 "00000409" を書いて TRUE @test(sake::guests keyboard::the_default_host_matches_windows) @test(the_layout_name_is_written)
pub fn layout_name(mut state: Keyboard<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    put(&mut state.guest, out, NAME_US)?;
    Ok(Answer::new(TRUE))
}

/// GetKeyboardLayoutNameW。
///
/// # 契約
/// - 拒む: 書けない場所は扱わない
/// - 後: 米国の配列の名前を UTF-16 で書いて TRUE @test(sake::guests appask::the_default_host_matches_windows) @test(the_wide_layout_name_is_written)
pub fn layout_name_w(mut state: Keyboard<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    put(&mut state.guest, out, NAME_US_WIDE)?;
    Ok(Answer::new(TRUE))
}

/// GetKeyboardState。
///
/// # 契約
/// - 拒む: 書けない場所は扱わない
/// - 後: 呼んだスレッドの同期のキーの状態 (待ち行列が無ければ [`queueless`]) の 256 バイトを書いて TRUE @test(sake::guests keyboard::the_default_host_matches_windows) @test(the_keys_are_read_and_written_back)
pub fn keyboard_state(mut state: Keyboard<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    let bytes = state.keys.map(Keys::bytes).absent_with(Absent::Unset, queueless);
    put(&mut state.guest, out, &bytes)?;
    Ok(Answer::new(TRUE))
}

/// MapVirtualKey の四つの形。
fn mapped((code, kind): (Number, ValueType)) -> Answer {
    if let Some(mapping) = Mapping::from_code(kind.0)
        && let Some(value) = map(code.0, mapping)
    {
        return Answer::new(value);
    }
    Answer::fail(WinError::INVALID_PARAMETER, 0)
}

/// MapVirtualKeyA・MapVirtualKeyW。
///
/// # 契約
/// - 後: 米国の配列の対応 (無ければ 0)。0 から 4 でない種類と、文字の無い仮想キーの文字は、最後のエラーを ERROR_INVALID_PARAMETER にして 0 @test(sake::guests keynames::the_default_host_matches_windows) @test(a_bad_mapping_kind_fails)
pub fn map_key(_: Keyboard<'_>, args: (Number, ValueType)) -> Result<Answer, Halt> {
    Ok(mapped(args))
}

/// MapVirtualKeyExA・MapVirtualKeyExW。
///
/// # 契約
/// - 拒む: 米国の配列でない HKL は扱わない
/// - 後: [`map_key`] と同じ答え @test(sake::guests keynames::the_default_host_matches_windows) @test(a_bad_mapping_kind_fails)
pub fn map_key_ex(_: Keyboard<'_>, (code, kind, hkl): (Number, ValueType, Hkl)) -> Result<Answer, Halt> {
    us_layout(hkl)?;
    Ok(mapped((code, kind)))
}

/// ToAscii と ToAsciiEx の形。
fn ascii(guest: &mut Guest<'_>, (vk, scan): (VirtualKey, ScanCode), (keys, out): (Va, Va), flags: Flags) -> Result<Answer, Halt> {
    if flags.0 != 0 {
        return Err(refused(User32Case::MenuCheckMark));
    }
    let keys = Keys::from_bytes(read_state(guest, keys)?);
    let Some(char) = typed(vk, scan, &keys) else { return Ok(Answer::new(0)) };
    put(guest, out, &[char])?;
    Ok(Answer::new(1))
}

/// ToAscii。
///
/// # 契約
/// - 拒む: メニューの印、読めない状態、書けない場所は扱わない
/// - 後: 押したキーが文字になれば WORD の下位のバイトだけに書いて 1、離したキーか文字にならなければ何も書かずに 0 @test(sake::guests keyboard::the_default_host_matches_windows) @test(a_pressed_key_becomes_one_character)
pub fn to_ascii(mut state: Keyboard<'_>, (vk, scan, keys, out, flags): (VirtualKey, ScanCode, Va, Va, Flags)) -> Result<Answer, Halt> {
    ascii(&mut state.guest, (vk, scan), (keys, out), flags)
}

/// ToAsciiEx。
///
/// # 契約
/// - 拒む: [`to_ascii`] の拒むものと米国の配列でない HKL
/// - 後: [`to_ascii`] と同じ答え @test(sake::guests keynames::the_default_host_matches_windows) @test(a_pressed_key_becomes_one_character)
pub fn to_ascii_ex(mut state: Keyboard<'_>, (vk, scan, keys, out, flags, hkl): (VirtualKey, ScanCode, Va, Va, Flags, Hkl)) -> Result<Answer, Halt> {
    us_layout(hkl)?;
    ascii(&mut state.guest, (vk, scan), (keys, out), flags)
}

/// ToUnicode と ToUnicodeEx の形。
fn unicode(guest: &mut Guest<'_>, (vk, scan): (VirtualKey, ScanCode), (keys, out, len): (Va, Va, DataLength), flags: Flags) -> Result<Answer, Halt> {
    if flags.0 != 0 {
        return Err(refused(User32Case::Mark));
    }
    if len.0 == 0 || len.0 > UNICODE_LIMIT {
        return Err(refused(User32Case::PlaceZeroOrOver256));
    }
    let keys = Keys::from_bytes(read_state(guest, keys)?);
    let char = typed(vk, scan, &keys);
    let units: Vec<u8> = (0..len.0).flat_map(|at| [char.filter(|_| at == 0).absent(Absent::Unset, 0), 0]).collect();
    put(guest, out, &units)?;
    Ok(Answer::new(u32::from(char.is_some())))
}

/// ToUnicode。
///
/// # 契約
/// - 拒む: 印、長さが 0 か 256 を超える場所、読めない状態、書けない場所は扱わない
/// - 後: 場所の全てを 0 にし、押したキーが文字になれば UTF-16 の一文字を先頭に書いて 1、離したキーか文字にならなければ 0 @test(sake::guests keyboard::the_default_host_matches_windows) @test(a_pressed_key_becomes_one_character)
pub fn to_unicode(mut state: Keyboard<'_>, (vk, scan, keys, out, len, flags): (VirtualKey, ScanCode, Va, Va, DataLength, Flags)) -> Result<Answer, Halt> {
    unicode(&mut state.guest, (vk, scan), (keys, out, len), flags)
}

/// ToUnicodeEx。
///
/// # 契約
/// - 拒む: [`to_unicode`] の拒むものと米国の配列でない HKL
/// - 後: [`to_unicode`] と同じ答え @test(sake::guests keynames::the_default_host_matches_windows) @test(a_pressed_key_becomes_one_character)
pub fn to_unicode_ex(mut state: Keyboard<'_>, (vk, scan, keys, out, len, flags, hkl): (VirtualKey, ScanCode, Va, Va, DataLength, Flags, Hkl)) -> Result<Answer, Halt> {
    us_layout(hkl)?;
    unicode(&mut state.guest, (vk, scan), (keys, out, len), flags)
}

/// GetKeyboardType。
///
/// # 契約
/// - 後: 種類 0・1・2 は米国の配列の実機の値、他の種類は 0。最後のエラーは変えない @test(sake::guests keyboard::the_default_host_matches_windows) @test(the_keyboard_type_has_three_answers)
pub fn keyboard_type(_: Keyboard<'_>, (kind,): (ValueType,)) -> Result<Answer, Halt> {
    let value = usize::try_from(kind.0).ok().and_then(|at| KEYBOARD_TYPE.get(at)).copied().absent(Absent::OutOfRange, 0);
    Ok(Answer::new(value))
}

//! `UnDecorateSymbolName`・`UnDecorateSymbolNameW` の処理。

use sake_winapi::args::{Capacity, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::undecorate;
use crate::cases::ImagehlpCase;

/// 読む修飾名の長さの上限。
const LIMIT: usize = 0x1_0000;

/// `UnDecorateSymbolName(修飾名, 入れ物, 入れ物の字の数, 旗)`。書いた字の数を返す。
///
/// # 契約
/// - 後: 入れ物の字の数より 2 少ない字まで書いて 0 で終える。NULL と 0 は ERROR_INVALID_PARAMETER で 0 @test(the_room_bounds_what_is_written) @test(sake::guests undname::the_default_host_matches_windows)
///
/// # Errors
///
/// 長すぎる名前と、触れられない番地。
pub fn undecorate_symbol_name(mut guest: Guest<'_>, (name, out, Capacity(room), Flags(flags)): (Va, Va, Capacity, Flags)) -> Result<Answer, Halt> {
    if name.get() == 0 || out.get() == 0 || room == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let mangled = guest.c_string(name, LIMIT)?.ok_or_else(|| refused(ImagehlpCase::LongDecoratedName))?;
    let (plain, written) = cut(undecorate(&mangled, flags), room.saturating_sub(2))?;
    guest.write(out, &[plain.as_slice(), &[0]].concat())?;
    Ok(Answer::new(written))
}

/// `UnDecorateSymbolNameW`。
///
/// # 契約
/// - 後: 入れ物の字の数より 1 少ない字まで書いて 0 で終える @test(sake::guests undname::the_default_host_matches_windows)
///
/// # Errors
///
/// ASCII でない名前、長すぎる名前、触れられない番地。
pub fn undecorate_symbol_name_w(mut guest: Guest<'_>, (name, out, Capacity(room), Flags(flags)): (Va, Va, Capacity, Flags)) -> Result<Answer, Halt> {
    if name.get() == 0 || out.get() == 0 || room == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let units = guest.wide_string(name, LIMIT)?.ok_or_else(|| refused(ImagehlpCase::LongDecoratedName))?;
    let mut mangled = Vec::with_capacity(units.len());
    for unit in units {
        let byte = u8::try_from(unit).ok().filter(u8::is_ascii);
        mangled.push(byte.ok_or_else(|| refused(ImagehlpCase::WideDecoratedName))?);
    }
    let (plain, written) = cut(undecorate(&mangled, flags), room.saturating_sub(1))?;
    let bytes: Vec<u8> = plain.iter().copied().chain([0]).flat_map(|byte| u16::from(byte).to_le_bytes()).collect();
    guest.write(out, &bytes)?;
    Ok(Answer::new(written))
}

/// `plain` の初めの `limit` 字と、その数。
fn cut(mut plain: Vec<u8>, limit: u32) -> Result<(Vec<u8>, u32), Halt> {
    plain.truncate(sake_num::host_len(limit));
    let length = sake_num::len32(plain.len()).ok_or_else(|| refused(ImagehlpCase::LongDecoratedName))?;
    Ok((plain, length))
}

/// 扱わない使い方の失敗。
fn refused(case: ImagehlpCase) -> Halt {
    Halt::Refused(case.into())
}

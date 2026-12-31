//! `UnDecorateSymbolName` の処理。

use sake_winapi::args::{Capacity, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{undecorate, undname};
use crate::cases::ImagehlpCase;

/// 読む修飾名の長さの上限。
const LIMIT: usize = 0x1_0000;

/// `UnDecorateSymbolName(修飾名, 入れ物, 入れ物の字の数, 旗)`。書いた字の数を返す。
///
/// # 契約
/// - 後: 入れ物の字の数より 2 少ない字まで書いて 0 で終える。NULL と 3 より小さい大きさは ERROR_INVALID_PARAMETER で 0 @test(the_room_bounds_what_is_written) @test(sake::guests undname::the_default_host_matches_windows)
///
/// # Errors
///
/// 長すぎる名前と、触れられない番地。
pub fn undecorate_symbol_name(mut guest: Guest<'_>, (name, out, Capacity(room), Flags(flags)): (Va, Va, Capacity, Flags)) -> Result<Answer, Halt> {
    if name.get() == 0 || out.get() == 0 || room <= 2 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let mangled = guest.c_string(name, LIMIT)?.ok_or_else(|| refused(ImagehlpCase::LongDecoratedName))?;
    // 型だけの指定で型でない名前の Windows の答えは、名前ごとに違う壊れた字になる
    if flags & super::flag::TYPE_ONLY != 0 && undname(&mangled, flags).is_none() {
        return Err(refused(ImagehlpCase::TypeOnlyName));
    }
    let mut plain = undecorate(&mangled, flags);
    plain.truncate(sake_num::host_len(room.saturating_sub(2)));
    let written = sake_num::len32(plain.len()).ok_or_else(|| refused(ImagehlpCase::LongDecoratedName))?;
    guest.write(out, &[plain.as_slice(), &[0]].concat())?;
    Ok(Answer::new(written))
}

/// 扱わない使い方の失敗。
fn refused(case: ImagehlpCase) -> Halt {
    Halt::Refused(case.into())
}

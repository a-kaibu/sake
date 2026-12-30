//! `InternetCrackUrlA`・`InternetCrackUrlW` の処理。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::read::{Parts, Slot, url};
use super::write::Output;
use super::{Mode, Parsed, Refusal, crack};

/// ERROR_INTERNET_INVALID_URL (guest/crackurl.golden)。
const INVALID_URL: WinError = WinError::code::<12005>();
/// ERROR_INTERNET_UNRECOGNIZED_SCHEME (guest/crackurl.golden)。
const UNRECOGNIZED_SCHEME: WinError = WinError::code::<12006>();

/// 呼び出しの引数。
#[derive(Debug, Clone, Copy)]
pub struct Call {
    /// URL。
    pub url: Va,
    /// URL の文字の数。0 は終わりの 0 まで。
    pub length: u32,
    /// `dwFlags`。
    pub flags: u32,
    /// URL_COMPONENTS。
    pub parts: Va,
    /// 呼んだプログラムの番地の幅。
    pub width: Word,
}

/// ポインタを返す先の、呼んだ側の URL とは別の入れ物に要るバイトの数。フラグがあり、ポインタを求める部分がある A の呼び出しだけが
/// 使う (Windows は関数の中の写しを指す)。
///
/// # Errors
///
/// 読めない番地。
///
/// # 契約
/// - 後: 上の通り @test(sake::guests crackurl::the_default_host_matches_windows)
pub fn scratch_size(guest: &mut Guest<'_>, call: Call, wide: bool) -> Result<Option<u32>, Halt> {
    if wide || call.url.get() == 0 || call.parts.get() == 0 {
        return Ok(None);
    }
    let Some(parts) = Parts::read(guest, call.parts, call.width)? else { return Ok(None) };
    let flagged = Mode::of(call.flags).is_some_and(|mode| mode != Mode::Plain);
    if !(flagged && parts.has(Slot::is_pointer) && parts.has(Slot::holds)) {
        return Ok(None);
    }
    let text = url(guest, call, wide)?;
    Ok(Some(sake_num::len32(text.len().saturating_add(1)).absent(Absent::OutOfRange, u32::MAX)))
}

/// `InternetCrackUrl`。`scratch` は [`scratch_size`] が求めた入れ物。
///
/// # Errors
///
/// 読み書きできない番地。
///
/// # 契約
/// - 後: guest/crackurl.golden の通り @test(sake::guests crackurl::the_default_host_matches_windows)
pub fn crack_url(mut guest: Guest<'_>, call: Call, wide: bool, scratch: Option<Va>) -> Result<Answer, Halt> {
    let invalid = Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    if call.url.get() == 0 || call.parts.get() == 0 {
        return invalid;
    }
    let (Some(parts), Some(mode)) = (Parts::read(&mut guest, call.parts, call.width)?, Mode::of(call.flags)) else { return invalid };
    if mode != Mode::Plain && !parts.has(Slot::holds) {
        return invalid;
    }
    let text = url(&mut guest, call, wide)?;
    if !wide {
        parts.clear(&mut guest)?;
    }
    let Parsed { work, parts: cracked } = crack(&text, mode, parts.extra_wanted(wide));
    if !wide && mode == Mode::Plain && work != text {
        guest.write(call.url, &work)?;
    }
    let cracked = match cracked {
        Ok(cracked) => cracked,
        Err(Refusal::Invalid) => return Ok(Answer::fail(INVALID_URL, 0)),
        Err(Refusal::Unrecognized) => return Ok(Answer::fail(UNRECOGNIZED_SCHEME, 0)),
    };
    let mut base = call.url;
    if let Some(place) = scratch {
        guest.write(place, &[work.as_slice(), &[0]].concat())?;
        base = place;
    }
    let mut output = Output { parts: &parts, text: &text, work: &work, cracked: &cracked, mode, wide, base, short: false, lossy: false };
    let written = if wide { output.wide(&mut guest)? } else { output.narrow(&mut guest)? };
    if !written {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    Ok(match (output.short, output.lossy) {
        (true, _) => Answer::fail(WinError::INSUFFICIENT_BUFFER, 0),
        (false, true) => Answer::fail(WinError::NO_UNICODE_TRANSLATION, 1),
        (false, false) => Answer::fail(WinError::SUCCESS, 1),
    })
}

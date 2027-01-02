//! `InternetCanonicalizeUrlA`・`InternetCanonicalizeUrlW` の処理。

use sake_winapi::args::Flags;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{KNOWN_FLAGS, canonicalize};
use crate::WininetCase;
use crate::http::strings::{put, read, word};

/// 呼び出しの引数。
#[derive(Debug, Clone, Copy)]
struct Call {
    /// URL。
    url: Va,
    /// 書き換えた URL の入れ物。
    buffer: Va,
    /// 入れ物の文字の数の置き場。
    length: Va,
    /// `dwFlags`。
    flags: u32,
    /// 文字列の形。
    kind: Encoding,
}

/// `InternetCanonicalizeUrl`。
///
/// # Errors
///
/// 知らない旗、ASCII でない W の URL、読み書きできない番地。
///
/// # 契約
/// - 後: guest/canonurl.golden の通り @test(sake::guests canonurl::the_default_host_matches_windows)
fn canonicalize_url(mut guest: Guest<'_>, call: Call) -> Result<Answer, Halt> {
    let invalid = Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    if call.url.get() == 0 || call.buffer.get() == 0 || call.length.get() == 0 {
        return invalid;
    }
    if call.flags & !KNOWN_FLAGS != 0 {
        return Err(Halt::Refused(WininetCase::UnmeasuredUrl.into()));
    }
    let Some(url) = read(&mut guest, call.url, call.kind)? else { return invalid };
    if call.kind == Encoding::Wide && !url.is_ascii() {
        return Err(Halt::Refused(WininetCase::NonAsciiText.into()));
    }
    let room = word(&mut guest, call.length)?;
    if room == 0 {
        return invalid;
    }
    let mut answer = canonicalize(&url, call.flags);
    let length = sake_num::len32(answer.len()).ok_or_else(|| Halt::Refused(WininetCase::LongText.into()))?;
    // 長さは字の数。入れ物が足りなければ終わりの 0 を含む要る数を書き、足りれば 0 を含まない数を書く。
    if room <= length {
        put(&mut guest, call.length, &length.saturating_add(1).to_le_bytes())?;
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    }
    answer.push(0);
    let bytes: Vec<u8> = match call.kind {
        Encoding::Ansi => answer,
        Encoding::Wide => answer.iter().flat_map(|&byte| u16::from(byte).to_le_bytes()).collect(),
    };
    put(&mut guest, call.buffer, &bytes)?;
    put(&mut guest, call.length, &length.to_le_bytes())?;
    Ok(Answer::fail(WinError::SUCCESS, 1))
}

/// `InternetCanonicalizeUrlA(URL, 入れ物, 文字の数, フラグ)`。
///
/// # Errors
///
/// 知らない旗と、読み書きできない番地。
pub fn internet_canonicalize_url_a(guest: Guest<'_>, (url, buffer, length, flags): (Va, Va, Va, Flags)) -> Result<Answer, Halt> {
    canonicalize_url(guest, Call { url, buffer, length, flags: flags.0, kind: Encoding::Ansi })
}

/// `InternetCanonicalizeUrlW`。
///
/// # Errors
///
/// 知らない旗、ASCII でない URL、読み書きできない番地。
pub fn internet_canonicalize_url_w(guest: Guest<'_>, (url, buffer, length, flags): (Va, Va, Va, Flags)) -> Result<Answer, Halt> {
    canonicalize_url(guest, Call { url, buffer, length, flags: flags.0, kind: Encoding::Wide })
}

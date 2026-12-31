//! `InternetCanonicalizeUrlA`・`InternetCanonicalizeUrlW` の処理。

use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{KNOWN_FLAGS, canonicalize};
use crate::WininetCase;
use crate::http::Kind;
use crate::http::strings::{Output, deliver, read, word};

/// 呼び出しの引数。
#[derive(Debug, Clone, Copy)]
pub struct Call {
    /// URL。
    pub url: Va,
    /// 書き換えた URL の入れ物。
    pub buffer: Va,
    /// 入れ物の文字の数の置き場。
    pub length: Va,
    /// `dwFlags`。
    pub flags: u32,
    /// 文字列の形。
    pub kind: Kind,
}

/// `InternetCanonicalizeUrl`。
///
/// # Errors
///
/// 知らない旗、ASCII でない W の URL、読み書きできない番地。
///
/// # 契約
/// - 後: guest/canonurl.golden の通り @test(sake::guests canonurl::the_default_host_matches_windows)
pub fn canonicalize_url(mut guest: Guest<'_>, call: Call) -> Result<Answer, Halt> {
    let invalid = Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    if call.url.get() == 0 || call.buffer.get() == 0 || call.length.get() == 0 {
        return invalid;
    }
    if call.flags & !KNOWN_FLAGS != 0 {
        return Err(Halt::Refused(WininetCase::UnmeasuredUrl.into()));
    }
    let Some(url) = read(&mut guest, call.url, call.kind)? else { return invalid };
    if call.kind == Kind::Wide && !url.is_ascii() {
        return Err(Halt::Refused(WininetCase::NonAsciiText.into()));
    }
    let answer = canonicalize(&url, call.flags);
    let units = word(&mut guest, call.length)?;
    let (bytes, room) = match call.kind {
        Kind::Ansi => (answer, units),
        Kind::Wide => (answer.iter().flat_map(|&byte| u16::from(byte).to_le_bytes()).collect(), units.saturating_mul(2)),
    };
    let written = match call.kind {
        Kind::Ansi => sake_num::len32(bytes.len()),
        Kind::Wide => sake_num::len32(bytes.len() / 2),
    };
    let written = written.ok_or_else(|| Halt::Refused(WininetCase::LongText.into()))?;
    let out = Output { buffer: call.buffer, size: call.length, room };
    Ok(if deliver(&mut guest, out, bytes, call.kind, written)? { Answer::fail(WinError::SUCCESS, 1) } else { Answer::fail(WinError::INSUFFICIENT_BUFFER, 0) })
}

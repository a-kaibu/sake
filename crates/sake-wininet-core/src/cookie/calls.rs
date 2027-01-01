//! `InternetSetCookie`・`InternetSetCookieEx`・`InternetGetCookie`・`InternetGetCookieEx`。
//!
//! 全て Windows 実機で測った (docs/measured/wininet.md)。`InternetGetCookie` の名前の引数は見ない。

use sake_winapi::encoding::Encoding;
use kome::ProcessId;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::SizeT;
use sake_winapi::step::{Answer, Halt};

use super::line::parse;
use super::site::{Refusal, site};
use super::{Caller, Jar};
use crate::http::strings::{put, read, word};
use crate::WininetCase;

/// INTERNET_COOKIE_IS_SECURE。
const IS_SECURE: u32 = 0x1;
/// INTERNET_COOKIE_HTTPONLY。
const HTTP_ONLY: u32 = 0x2000;
/// `名前=値; 属性` の長さの上限。
const LONGEST_LINE: usize = 5117;

/// COOKIE_STATE_ACCEPT。
const ACCEPTED: u32 = 1;
/// COOKIE_STATE_REJECT。
const REJECTED: u32 = 5;

/// Cookie の関数が借りる状態。
pub struct Cookies<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 保管庫。
    pub jar: &'a mut Jar,
    /// 呼んだプロセス。
    pub process: ProcessId,
    /// 今 (FILETIME)。
    pub now: u64,
}

/// URL の誤りの最後のエラー。
const fn error_of(refusal: Refusal) -> WinError {
    match refusal {
        Refusal::Invalid => WinError::code::<12005>(),
        Refusal::Unrecognized => WinError::code::<12006>(),
        Refusal::Scheme | Refusal::File => WinError::INVALID_PARAMETER,
    }
}

/// 書いた結果。
enum Written {
    Accepted,
    /// HttpOnly を扱えない呼び出し。
    Denied,
    Failed(WinError),
}

/// `url` に `名前=データ` を書く。
fn write(state: &mut Cookies<'_>, (url, name, data): (Va, Va, Va), flags: u32, kind: Encoding) -> Result<Written, Halt> {
    let name = read(&mut state.guest, name, kind)?;
    let (Some(url), Some(data)) = (read(&mut state.guest, url, kind)?, read(&mut state.guest, data, kind)?) else {
        return Ok(Written::Failed(WinError::INVALID_PARAMETER));
    };
    let site = match site(&url) {
        Ok(site) => site,
        // file: の Cookie は書けるが、読めない
        Err(Refusal::File) => return Ok(Written::Accepted),
        Err(refusal) => return Ok(Written::Failed(error_of(refusal))),
    };
    let text = match name {
        Some(name) => [name.as_slice(), b"=", &data].concat(),
        None => data,
    };
    if text.len() > LONGEST_LINE {
        return Ok(Written::Failed(WinError::code::<122>()));
    }
    let line = parse(&text);
    let caller = Caller { process: state.process, http_only: flags & HTTP_ONLY != 0 };
    if line.http_only && !caller.http_only {
        return Ok(Written::Denied);
    }
    let Ok(mut setting) = line.setting(&site, state.now) else { return Ok(Written::Failed(WinError::INVALID_PARAMETER)) };
    setting.secure = setting.secure || flags & IS_SECURE != 0;
    Ok(if state.jar.store(setting, caller) { Written::Accepted } else { Written::Denied })
}

fn set(mut state: Cookies<'_>, args: (Va, Va, Va), kind: Encoding) -> Result<Answer, Halt> {
    Ok(match write(&mut state, args, 0, kind)? {
        Written::Accepted => Answer::fail(WinError::SUCCESS, 1),
        Written::Denied => Answer::fail(WinError::code::<4317>(), 0),
        Written::Failed(error) => Answer::fail(error, 0),
    })
}

fn set_ex(mut state: Cookies<'_>, (url, name, data, flags): (Va, Va, Va, Number), kind: Encoding) -> Result<Answer, Halt> {
    Ok(match write(&mut state, (url, name, data), flags.0, kind)? {
        Written::Accepted => Answer::fail(WinError::SUCCESS, ACCEPTED),
        Written::Denied => Answer::fail(WinError::code::<4317>(), REJECTED),
        Written::Failed(error) => Answer::fail(error, 0),
    })
}

/// 読む入れ物と大きさの置き場。
struct Room {
    buffer: Va,
    size: Va,
}

/// `url` の Cookie を入れ物へ書く。
fn get(mut state: Cookies<'_>, url: Va, out: Room, flags: u32, kind: Encoding) -> Result<Answer, Halt> {
    let url = read(&mut state.guest, url, kind)?;
    let Some(url) = url.filter(|_| out.size.get() != 0) else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)) };
    let found = match site(&url) {
        Ok(site) => state.jar.header(&site, Caller { process: state.process, http_only: flags & HTTP_ONLY != 0 }, state.now),
        Err(Refusal::File) => None,
        Err(refusal) => {
            put(&mut state.guest, out.size, &0u32.to_le_bytes())?;
            return Ok(Answer::fail(error_of(refusal), 0));
        }
    };
    let Some(found) = found else {
        put(&mut state.guest, out.size, &0u32.to_le_bytes())?;
        return Ok(Answer::fail(WinError::code::<259>(), 0));
    };
    let (mut bytes, unit) = match kind {
        Encoding::Ansi => (found, 1),
        Encoding::Wide => (found.iter().map(|&byte| if byte.is_ascii() { Ok([byte, 0]) } else { Err(Halt::Refused(WininetCase::NonAsciiText.into())) }).collect::<Result<Vec<_>, _>>()?.concat(), 2),
    };
    bytes.resize(bytes.len().saturating_add(unit), 0);
    let needed = sake_num::len32(bytes.len()).ok_or(Halt::Refused(WininetCase::LongText.into()))?;
    let units = match kind {
        Encoding::Ansi => needed,
        Encoding::Wide => needed / 2,
    };
    let done = Answer::fail(WinError::SUCCESS, 1);
    if out.buffer.get() == 0 {
        put(&mut state.guest, out.size, &needed.to_le_bytes())?;
        return Ok(done);
    }
    // 渡された大きさは単位の数、足りないときに返す大きさはバイトの数
    if word(&mut state.guest, out.size)? < units {
        put(&mut state.guest, out.size, &needed.to_le_bytes())?;
        return Ok(Answer::fail(WinError::code::<122>(), 0));
    }
    put(&mut state.guest, out.buffer, &bytes)?;
    put(&mut state.guest, out.size, &units.to_le_bytes())?;
    Ok(done)
}

macro_rules! entry {
    ($(#[$doc:meta])* $name:ident, $args:ty, $run:expr) => {
        $(#[$doc])*
        ///
        /// # Errors
        ///
        /// 読み書きできない番地、ASCII でない値を UTF-16 で答える。
        pub fn $name(state: Cookies<'_>, args: $args) -> Result<Answer, Halt> {
            let run: fn(Cookies<'_>, $args) -> Result<Answer, Halt> = $run;
            run(state, args)
        }
    };
}

entry!(
    /// `InternetSetCookieA(URL, 名前, データ)`。
    set_a, (Va, Va, Va), |state, args| set(state, args, Encoding::Ansi)
);
entry!(
    /// `InternetSetCookieW(URL, 名前, データ)`。
    set_w, (Va, Va, Va), |state, args| set(state, args, Encoding::Wide)
);
entry!(
    /// `InternetSetCookieExA(URL, 名前, データ, 旗, 予約)`。予約は見ない。
    set_ex_a, (Va, Va, Va, Number, SizeT), |state, (url, name, data, flags, _)| set_ex(state, (url, name, data, flags), Encoding::Ansi)
);
entry!(
    /// `InternetSetCookieExW(URL, 名前, データ, 旗, 予約)`。予約は見ない。
    set_ex_w, (Va, Va, Va, Number, SizeT), |state, (url, name, data, flags, _)| set_ex(state, (url, name, data, flags), Encoding::Wide)
);
entry!(
    /// `InternetGetCookieA(URL, 名前, 入れ物, 大きさ)`。
    get_a, (Va, Va, Va, Va), |state, (url, _, buffer, size)| get(state, url, Room { buffer, size }, 0, Encoding::Ansi)
);
entry!(
    /// `InternetGetCookieW(URL, 名前, 入れ物, 大きさ)`。
    get_w, (Va, Va, Va, Va), |state, (url, _, buffer, size)| get(state, url, Room { buffer, size }, 0, Encoding::Wide)
);
entry!(
    /// `InternetGetCookieExA(URL, 名前, 入れ物, 大きさ, 旗, 予約)`。予約は見ない。
    get_ex_a, (Va, Va, Va, Va, Number, Va), |state, (url, _, buffer, size, flags, _)| get(state, url, Room { buffer, size }, flags.0, Encoding::Ansi)
);
entry!(
    /// `InternetGetCookieExW(URL, 名前, 入れ物, 大きさ, 旗, 予約)`。予約は見ない。
    get_ex_w, (Va, Va, Va, Va, Number, Va), |state, (url, _, buffer, size, flags, _)| get(state, url, Room { buffer, size }, flags.0, Encoding::Wide)
);

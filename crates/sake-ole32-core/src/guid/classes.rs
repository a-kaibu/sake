//! 文字列からクラスの GUID を引く ole32 の `CLSIDFromString` と `CLSIDFromProgID`。
//!
//! Windows 実機 (guest/clsidprog.golden・guest/clsidole.golden) で測った。
//! - NULL の文字列は 0 の GUID を書いて S_OK。空の文字列は何も書かずに CO_E_CLASSSTRING。
//! - `{` で始まる文字列は `{8-4-4-4-12}` の十六進として読み、部品ごとに読めたところまで出力先へ書く ([`braced`])。登録の
//!   有る無しは見ない。
//! - 他は ProgID として大文字と小文字を区別せずに登録を引く。プロセスで最初に引いたときだけ最後のエラーを
//!   ERROR_NO_TOKEN にする (OLE を初期化しているかによらない)。他の道は最後のエラーを変えない。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::calls::{E_INVALIDARG, S_OK, put};
use super::{Clsid, OPEN, braced};
use crate::cases::Ole32Case;

#[cfg(test)]
mod tests;

/// CO_E_CLASSSTRING。
const CO_E_CLASSSTRING: u32 = 0x8004_01F3;
/// 読む単位の上限 (これより長い文字列は測っていない)。
const TEXT_LIMIT: usize = 256;

/// Shell.Explorer.2 (WebBrowser、{8856F961-340A-11D0-A96B-00C04FD705A2})。
pub const CLSID_WEB_BROWSER: Clsid = [0x61, 0xF9, 0x56, 0x88, 0x0A, 0x34, 0xD0, 0x11, 0xA9, 0x6B, 0x00, 0xC0, 0x4F, 0xD7, 0x05, 0xA2];
/// Shell.Explorer.1 ({EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B})。
const CLSID_WEB_BROWSER_V1: Clsid = [0xC3, 0x2A, 0xB2, 0xEA, 0xC1, 0x30, 0xCF, 0x11, 0xA7, 0xEB, 0x00, 0x00, 0xC0, 0x5B, 0xAE, 0x0B];

/// 測った ProgID とクラスの GUID。
static PROG_IDS: [(&str, Clsid); 3] = [
    ("Shell.Explorer", CLSID_WEB_BROWSER),
    ("Shell.Explorer.1", CLSID_WEB_BROWSER_V1),
    ("Shell.Explorer.2", CLSID_WEB_BROWSER),
];

/// クラスの引き方が覚える、プロセスで一度だけのこと。
pub struct Classes<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// ProgID を引いた (CLSIDFromString)。
    pub opened: &'a mut bool,
    /// クラスを返した CLSIDFromProgID があった。
    pub found: &'a mut bool,
    /// クラスを返さない CLSIDFromProgID があった。
    pub missed: &'a mut bool,
}

/// 測った ProgID `text` のクラス。ASCII の大文字と小文字は区別しない。
fn prog_id(text: &[u16]) -> Option<Clsid> {
    let name = text.iter().map(|&unit| u8::try_from(unit).ok()).collect::<Option<Vec<u8>>>()?;
    PROG_IDS.iter().find(|(known, _)| name.eq_ignore_ascii_case(known.as_bytes())).map(|&(_, id)| id)
}

/// クラスを指す文字列を読む。終わりの 0 は除く。
fn class_text(guest: &mut Guest<'_>, at: Va) -> Result<Vec<u16>, Halt> {
    let text = refuse_fault(guest.wide_string(at, TEXT_LIMIT), Ole32Case::UnreadableText)?;
    text.ok_or(Halt::Refused(Ole32Case::LongClassText.into()))
}

/// `CLSIDFromString(文字列, 出力先)`。
///
/// # 契約
/// - 拒む: 書けない出力先、読めないか 256 単位より長い文字列、測っていない ProgID (Windows の登録に有るか分からない) は `Unsupported`
/// - 後: NULL は 0 の GUID と S_OK、空は何も書かず CO_E_CLASSSTRING、`{` で始まれば [`braced`] の書く分と、正しい形なら S_OK で
///   他は CO_E_CLASSSTRING、測った ProgID はそのクラスと S_OK。最後のエラーは、プロセスで最初に ProgID を引いたときだけ
///   ERROR_NO_TOKEN @test(sake::guests clsidprog::the_default_host_matches_windows) @test(sake::guests clsidole::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn clsid_from_string(mut state: Classes<'_>, (text, out): (Va, Va)) -> Result<Answer, Halt> {
    if text.get() == 0 {
        return put(&mut state.guest, out, &[0; 16], S_OK);
    }
    let text = class_text(&mut state.guest, text)?;
    match text.first() {
        None => Ok(Answer::new(CO_E_CLASSSTRING)),
        Some(&OPEN) => {
            let read = braced(&text);
            let answer = if read.whole { S_OK } else { CO_E_CLASSSTRING };
            put(&mut state.guest, out, read.id.get(..read.written).absent(Absent::PastEnd, &read.id), answer)
        }
        Some(_) => {
            let id = prog_id(&text).ok_or(Halt::Refused(Ole32Case::UnmeasuredProgId.into()))?;
            let answer = put(&mut state.guest, out, &id, S_OK)?;
            if core::mem::replace(state.opened, true) { Ok(answer) } else { Ok(Answer::fail(WinError::NO_TOKEN, S_OK)) }
        }
    }
}

/// `CLSIDFromProgID(ProgID, 出力先)`。
///
/// # 契約
/// - 拒む: 書けない出力先、読めないか 256 単位より長い文字列、測っていない ProgID は `Unsupported`
/// - 後: どちらかが NULL なら何も書かず E_INVALIDARG。空は 0 の GUID と CO_E_CLASSSTRING で最後のエラーは変えない。`{` で始まる
///   文字列は 0 の GUID と CO_E_CLASSSTRING、測った ProgID はそのクラスと S_OK。この二つは、クラスを返す呼び出しと返さない呼び出しのそれぞれで、プロセスの最初の一度は
///   最後のエラーを 0、次からは ERROR_SXS_KEY_NOT_FOUND にする @test(sake::guests comerrs::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn clsid_from_prog_id(mut state: Classes<'_>, (text, out): (Va, Va)) -> Result<Answer, Halt> {
    if text.get() == 0 || out.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let text = class_text(&mut state.guest, text)?;
    let (id, answer) = match text.first() {
        None => return put(&mut state.guest, out, &[0; 16], CO_E_CLASSSTRING),
        Some(&OPEN) => ([0; 16], CO_E_CLASSSTRING),
        Some(_) => (prog_id(&text).ok_or(Halt::Refused(Ole32Case::UnmeasuredProgId.into()))?, S_OK),
    };
    put(&mut state.guest, out, &id, answer)?;
    let seen = if answer == S_OK { state.found } else { state.missed };
    let asked = core::mem::replace(seen, true);
    Ok(Answer::fail(if asked { WinError::SXS_KEY_NOT_FOUND } else { WinError::SUCCESS }, answer))
}

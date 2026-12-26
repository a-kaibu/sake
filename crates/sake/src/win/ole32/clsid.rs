//! 文字列からクラスの GUID を引く ole32 の `CLSIDFromString` と `CLSIDFromProgID`。
//!
//! Windows 実機 (guest/clsidprog.golden・guest/clsidole.golden) で測った。
//! - NULL の文字列は 0 の GUID を書いて S_OK。空の文字列は何も書かずに CO_E_CLASSSTRING。
//! - `{` で始まる文字列は `{8-4-4-4-12}` の十六進として読み、部品ごとに読めたところまで出力先へ書く ([`braced`])。登録の
//!   有る無しは見ない。
//! - 他は ProgID として大文字と小文字を区別せずに登録を引く。プロセスで最初に引いたときだけ最後のエラーを
//!   ERROR_NO_TOKEN にする (OLE を初期化しているかによらない)。他の道は最後のエラーを変えない。

use sake_num::{Absent, OrAbsent as _};
use crate::end::End;
use crate::guest::Va;
use crate::text::Wide;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Ole32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::Ole32;
use crate::win::ole32::com::S_OK;
use sake_ole32_core::guid::{Clsid, OPEN, braced};

/// 文字列からクラスを引く関数。
pub static APIS: [Api; 2] = [
    api!(Ole32, "CLSIDFromProgID", clsid_from_prog_id),
    api!(Ole32, "CLSIDFromString", clsid_from_string),
];

/// CO_E_CLASSSTRING。
const CO_E_CLASSSTRING: u32 = 0x8004_01F3;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 読む単位の上限 (これより長い文字列は測っていない)。
const TEXT_LIMIT: usize = 256;

/// Shell.Explorer.2 (WebBrowser、{8856F961-340A-11D0-A96B-00C04FD705A2})。
pub(in crate::win) const CLSID_WEB_BROWSER: Clsid = [0x61, 0xF9, 0x56, 0x88, 0x0A, 0x34, 0xD0, 0x11, 0xA9, 0x6B, 0x00, 0xC0, 0x4F, 0xD7, 0x05, 0xA2];
/// Shell.Explorer.1 ({EAB22AC3-30C1-11CF-A7EB-0000C05BAE0B})。
const CLSID_WEB_BROWSER_V1: Clsid = [0xC3, 0x2A, 0xB2, 0xEA, 0xC1, 0x30, 0xCF, 0x11, 0xA7, 0xEB, 0x00, 0x00, 0xC0, 0x5B, 0xAE, 0x0B];

/// 測った ProgID とクラスの GUID。
static PROG_IDS: [(&str, Clsid); 3] = [
    ("Shell.Explorer", CLSID_WEB_BROWSER),
    ("Shell.Explorer.1", CLSID_WEB_BROWSER_V1),
    ("Shell.Explorer.2", CLSID_WEB_BROWSER),
];

/// 測った ProgID `text` のクラス。
///
/// # 契約
/// - 拒む: 測った ProgID でなければ `None`
/// - 後: ASCII の大文字と小文字を区別せずに同じ ProgID のクラスの GUID @test(sake::guests clsidprog::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどれでも (比べるだけ)
fn prog_id(text: &Wide) -> Option<Clsid> {
    let name = text.ascii()?;
    for (known, id) in &PROG_IDS {
        if name.eq_ignore_ascii_case(known.as_bytes()) {
            return Some(*id);
        }
    }
    None
}

/// クラスを指す文字列を読む。
///
/// # 契約
/// - 拒む: 読めないか 256 単位より長い文字列は `Unsupported`
/// - 後: 終わりの 0 を除く単位 @test(sake::guests clsidprog::the_default_host_matches_windows) @test(sake::guests comerrs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, Va) -> Result<Wide, End>)]
fn class_text(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, at: Va) -> Result<Wide, End> {
    match abi::read_wide(ctx.process(), ctx.env(), at, TEXT_LIMIT).or_fault()? {
        Ok(Some(text)) => Ok(text),
        Ok(None) => Err(unsupported(api, Ole32Case::LongClassText)),
        Err(_) => Err(unsupported(api, Ole32Case::UnreadableText)),
    }
}

/// `CLSIDFromString(文字列, 出力先)`。
///
/// # 契約
/// - 拒む: 書けない出力先、読めないか 256 単位より長い文字列、測っていない ProgID (Windows の登録に有るか分からない) は `Unsupported`
/// - 後: NULL は 0 の GUID と S_OK、空は何も書かず CO_E_CLASSSTRING、`{` で始まれば [`braced`] の書く分と、正しい形なら S_OK で
///   他は CO_E_CLASSSTRING、測った ProgID はそのクラスと S_OK。最後のエラーは、プロセスで最初に ProgID を引いたときだけ
///   ERROR_NO_TOKEN @test(sake::guests clsidprog::the_default_host_matches_windows) @test(sake::guests clsidole::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — GUID を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Va, Va)) -> Result<Reply, End>)]
fn clsid_from_string(ctx: &mut Ctx<'_, '_, Ole32>, (text, out): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "CLSIDFromString";
    if text.get() == 0 {
        return write(ctx, API, out.get(), &[0; 16], S_OK);
    }
    let text = class_text(ctx, API, text)?;
    match text.units().first() {
        None => Ok(Reply::Return(CO_E_CLASSSTRING)),
        Some(&OPEN) => {
            let read = braced(text.units());
            let answer = if read.whole { S_OK } else { CO_E_CLASSSTRING };
            write(ctx, API, out.get(), read.id.get(..read.written).absent(Absent::PastEnd, &read.id), answer)
        }
        Some(_) => {
            let id = prog_id(&text).ok_or(unsupported(API, Ole32Case::UnmeasuredProgId))?;
            let reply = write(ctx, API, out.get(), &id, S_OK)?;
            if !core::mem::replace(&mut ctx.dll_mut().classes_opened, true) {
                ctx.set_last_error(WinError::NO_TOKEN)?;
            }
            Ok(reply)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — GUID を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Va, Va)) -> Result<Reply, End>)]
fn clsid_from_prog_id(ctx: &mut Ctx<'_, '_, Ole32>, (text, out): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "CLSIDFromProgID";
    if text.get() == 0 || out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let text = class_text(ctx, API, text)?;
    let (id, answer) = match text.units().first() {
        None => return write(ctx, API, out.get(), &[0; 16], CO_E_CLASSSTRING),
        Some(&OPEN) => ([0; 16], CO_E_CLASSSTRING),
        Some(_) => (prog_id(&text).ok_or(unsupported(API, Ole32Case::UnmeasuredProgId))?, S_OK),
    };
    let reply = write(ctx, API, out.get(), &id, answer)?;
    let ole32 = ctx.dll_mut();
    let seen = if answer == S_OK { &mut ole32.prog_id_found } else { &mut ole32.prog_id_missed };
    let asked = core::mem::replace(seen, true);
    ctx.set_last_error(if asked { WinError::SXS_KEY_NOT_FOUND } else { WinError::SUCCESS })?;
    Ok(reply)
}

/// `bytes` を出力先 `out` へ書いて `answer` を返す。
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, &[u8], u32) -> Result<Reply, End>)]
pub(super) fn write(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, out: u32, bytes: &[u8], answer: u32) -> Result<Reply, End> {
    if abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), bytes).or_fault()?.is_err() {
        return Err(unsupported(api, Ole32Case::UnwritableOut));
    }
    Ok(Reply::Return(answer))
}

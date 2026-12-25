//! 文字列からクラスの GUID を引く ole32 の `CLSIDFromString`。
//!
//! Windows 実機 (guest/clsidprog.golden・guest/clsidole.golden) で測った。
//! - NULL の文字列は 0 の GUID を書いて S_OK。空の文字列は何も書かずに CO_E_CLASSSTRING。
//! - `{` で始まる文字列は `{8-4-4-4-12}` の十六進として読み、部品ごとに読めたところまで出力先へ書く ([`braced`])。登録の
//!   有る無しは見ない。
//! - 他は ProgID として大文字と小文字を区別せずに登録を引く。プロセスで最初に引いたときだけ最後のエラーを
//!   ERROR_NO_TOKEN にする (OLE を初期化しているかによらない)。他の道は最後のエラーを変えない。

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

/// 文字列からクラスを引く関数。
pub static APIS: [Api; 1] = [
    api!(Ole32, "CLSIDFromString", clsid_from_string),
];

/// CO_E_CLASSSTRING。
const CO_E_CLASSSTRING: u32 = 0x8004_01F3;
/// 読む単位の上限 (これより長い文字列は測っていない)。
const TEXT_LIMIT: usize = 256;
/// 波括弧の GUID の長さ。
pub(super) const BRACED_LEN: usize = 38;
/// `{`。
pub(super) const OPEN: u16 = 0x7B;
/// `}`。
pub(super) const CLOSE: u16 = 0x7D;
/// `-`。
pub(super) const DASH: u16 = 0x2D;

/// クラスの GUID (メモリの並び)。
pub(in crate::win) type Clsid = [u8; 16];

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

/// 波括弧の GUID を読んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Braced {
    /// 読めた GUID (読めていない所は 0)。
    pub(super) id: Clsid,
    /// 出力先へ書く先頭のバイト数。
    pub(super) written: usize,
    /// 全体が正しい形か。
    pub(super) whole: bool,
}

/// 十六進の一桁。
///
/// # 契約
/// - 拒む: 0-9・A-F・a-f でなければ `None`
/// - 後: 桁の値 (16 未満) @kani(ole_clsid_hex_digit)
///
/// 篩型で絞らない: 単位はどの値でも (桁でなければ `None`)
#[flux_rs::spec(fn(u16) -> Option<u32>)]
fn digit(unit: u16) -> Option<u32> {
    char::from(u8::try_from(unit).ok()?).to_digit(16)
}

/// `text` の `start` から `len` 桁までの十六進の値と、続いた桁の数。
///
/// # 契約
/// - 後: 桁でない所か `len` 桁で止まり、そこまでの値 (最後の 8 桁) と桁の数 (`len` 以下) @kani(ole_clsid_braced)
///
/// 篩型で絞らない: 切れ端と位置はどの値でも (外は桁でないのと同じ)
#[flux_rs::spec(fn(&[u16], usize, usize) -> (u32, usize))]
fn digits(text: &[u16], start: usize, len: usize) -> (u32, usize) {
    let mut value = 0u32;
    for count in 0..len {
        let Some(next) = text.get(start.saturating_add(count)).copied().and_then(digit) else {
            return (value, count);
        };
        value = value.wrapping_shl(4) | next;
    }
    (value, len)
}

/// `text` の `start` からの `len` 桁の部品の値。`dash` なら直後の `-` まで要る。
///
/// # 契約
/// - 拒む: 桁が足りないか、要る `-` が無ければ `None`
/// - 後: 部品の値 @kani(ole_clsid_braced)
///
/// 篩型で絞らない: 切れ端と位置はどの値でも (外は桁でないのと同じ)
#[flux_rs::spec(fn(&[u16], usize, usize, bool) -> Option<u32>)]
fn part(text: &[u16], start: usize, len: usize, dash: bool) -> Option<u32> {
    let (value, count) = digits(text, start, len);
    let closed = !dash || text.get(start.saturating_add(len)) == Some(&DASH);
    (count == len && closed).then_some(value)
}

/// Data1 の後の部品 (文字の位置、桁の数、直後に `-` が要るか、GUID のバイトの位置)。
const PARTS: [(usize, usize, bool, usize); 10] = [
    (10, 4, true, 4),
    (15, 4, true, 6),
    (20, 2, false, 8),
    (22, 2, true, 9),
    (25, 2, false, 10),
    (27, 2, false, 11),
    (29, 2, false, 12),
    (31, 2, false, 13),
    (33, 2, false, 14),
    (35, 2, false, 15),
];

/// `{` で始まる文字列 (終わりの 0 を含まない) を GUID として読む。
///
/// Windows は部品ごとに出力先へ書く。Data1 は桁の途中で止まってもそこまでの値を書き、他の部品は桁が揃って (要る `-` も
/// あって) から書く。閉じる `}` と文字列の終わりは最後に確かめるので、そこだけ違う文字列は 16 バイトを全て書いて失敗する。
///
/// # 契約
/// - 後: `written` は 4・6・8〜16 のどれかで、`id` の先頭 `written` バイトが読めた部品。`whole` なら `written` は 16 @test(sake::guests clsidprog::the_default_host_matches_windows) @kani(ole_clsid_braced)
///
/// 篩型で絞らない: 切れ端はどの長さでも (外は桁でないのと同じ)
#[flux_rs::spec(fn(&[u16]) -> Braced)]
pub(super) fn braced(text: &[u16]) -> Braced {
    let mut id = [0u8; 16];
    let (first, count) = digits(text, 1, 8);
    put(&mut id, 0, &first.to_le_bytes());
    if count != 8 || text.get(9) != Some(&DASH) {
        return Braced { id, written: 4, whole: false };
    }
    for (start, len, dash, at) in PARTS {
        let Some(value) = part(text, start, len, dash) else {
            return Braced { id, written: at, whole: false };
        };
        let bytes = value.to_le_bytes();
        put(&mut id, at, bytes.get(..len / 2).unwrap_or(&[]));
    }
    Braced { id, written: 16, whole: text.len() == BRACED_LEN && text.get(BRACED_LEN - 1) == Some(&CLOSE) }
}

/// `id` の `at` から `bytes` を写す (収まらなければ何もしない)。
///
/// # 契約
/// - 後: 収まれば `at` からの並びが `bytes` @kani(ole_clsid_braced)
/// - 変える: id
#[flux_rs::spec(fn(&mut Clsid, usize, &[u8]))]
fn put(id: &mut Clsid, at: usize, bytes: &[u8]) {
    if let Some(slot) = id.get_mut(at..at.saturating_add(bytes.len())) {
        slot.copy_from_slice(bytes);
    }
}

/// 測った ProgID `text` のクラス。
///
/// # 契約
/// - 拒む: 測った ProgID でなければ `None`
/// - 後: ASCII の大文字と小文字を区別せずに同じ ProgID のクラスの GUID @test(sake::guests clsidprog::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどれでも (比べるだけ)
#[flux_rs::spec(fn(&Wide) -> Option<Clsid>)]
fn prog_id(text: &Wide) -> Option<Clsid> {
    let name = text.ascii()?;
    for (known, id) in &PROG_IDS {
        if name.eq_ignore_ascii_case(known.as_bytes()) {
            return Some(*id);
        }
    }
    None
}

/// # 契約
/// - 拒む: 書けない出力先、読めないか 256 単位より長い文字列、測っていない ProgID (Windows の登録に有るか分からない) は `Unsupported`
/// - 後: NULL は 0 の GUID と S_OK、空は何も書かず CO_E_CLASSSTRING、`{` で始まれば [`braced`] の書く分と、正しい形なら S_OK で
///   他は CO_E_CLASSSTRING、測った ProgID はそのクラスと S_OK。最後のエラーは、プロセスで最初に ProgID を引いたときだけ
///   ERROR_NO_TOKEN @test(sake::guests clsidprog::the_default_host_matches_windows) @test(sake::guests clsidole::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — GUID を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32, u32)) -> Result<Reply, End>)]
fn clsid_from_string(ctx: &mut Ctx<'_, '_, Ole32>, (text, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "CLSIDFromString";
    if text == 0 {
        return write(ctx, API, out, &[0; 16], S_OK);
    }
    let text = match abi::read_wide(ctx.process(), ctx.env(), Va::new(text), TEXT_LIMIT).or_fault()? {
        Ok(Some(text)) => text,
        Ok(None) => return Err(unsupported(API, Ole32Case::LongClassText)),
        Err(_) => return Err(unsupported(API, Ole32Case::UnreadableText)),
    };
    match text.units().first() {
        None => Ok(Reply::Return(CO_E_CLASSSTRING)),
        Some(&OPEN) => {
            let read = braced(text.units());
            let answer = if read.whole { S_OK } else { CO_E_CLASSSTRING };
            write(ctx, API, out, read.id.get(..read.written).unwrap_or(&read.id), answer)
        }
        Some(_) => {
            let id = prog_id(&text).ok_or(unsupported(API, Ole32Case::UnmeasuredProgId))?;
            let reply = write(ctx, API, out, &id, S_OK)?;
            if !core::mem::replace(&mut ctx.dll_mut().classes_opened, true) {
                ctx.set_last_error(WinError::NO_TOKEN)?;
            }
            Ok(reply)
        }
    }
}

/// `bytes` を出力先 `out` へ書いて `answer` を返す。
///
/// # 契約
/// - 拒む: 書けなければ `Unsupported` (測っていない)
/// - 後: `out` へ `bytes` を書いた答え `answer`
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, &[u8], u32) -> Result<Reply, End>)]
pub(super) fn write(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, out: u32, bytes: &[u8], answer: u32) -> Result<Reply, End> {
    if abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), bytes).or_fault()?.is_err() {
        return Err(unsupported(api, Ole32Case::UnwritableOut));
    }
    Ok(Reply::Return(answer))
}

#[cfg(kani)]
mod proofs;

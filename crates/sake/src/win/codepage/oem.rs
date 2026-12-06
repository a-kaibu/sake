//! user32 の OEM と ANSI の文字の変換: OemToCharA・CharToOemA・OemToCharBuffA・CharToOemBuffA。
//!
//! Windows 実機 (guest/oemchar.golden、CI は OEM 437・ANSI 1252) で測った規則:
//! - 変換はバイトごとの写しで、表 (`OEM_TO_CHAR`・`CHAR_TO_OEM`) は golden から build.rs が作る (build/oem.rs)。
//! - OemToCharA・CharToOemA は元の終わりの 0 まで写し (0 も書く)、TRUE を返す。同じ場所へも写せる。最後のエラーは変えない。
//! - 元か先 (か両方) が NULL なら FALSE で、最後のエラーは変えない。
//! - 元の一つ後ろへ写すと、Windows は 1 バイトずつ写しながら元の終わりの 0 を探すので、写した文字が元を伸ばし続けて
//!   access violation で止まる。sake はこの例外を作らないので、先が元の中 (元より後ろ) を指せば `Unsupported`。
//! - Buff の形はちょうど長さのバイトを写す (終わりの 0 の後ろも写す)。長さ 0 は何も書かずに TRUE。最後のエラーは変えない。
//!
//! 日本語の設定 (OEM と ANSI がどちらも 932) の写しは実機で測っていないので、932 の一バイトの文字 (先頭のバイトで
//! なく、Windows 実機の 932 の表で文字のあるもの) だけを、測った 932 の表で文字へ読んでバイトへ戻して写す。
//! 二バイトの文字と文字の無いバイトは `Unsupported`。

use super::cp932::{self, Encoded, Invalid};
use crate::end::End;
use crate::guest::Va;
use crate::mem::Memory;
use crate::run::CodePage;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::{Env, Reply, Windows};

/// OEM と ANSI の文字の変換の関数。
pub static APIS: [Api; 4] = [
    api!("user32", "OemToCharA", oem_to_char_a, 2),
    api!("user32", "CharToOemA", char_to_oem_a, 2),
    api!("user32", "OemToCharBuffA", oem_to_char_buff_a, 3),
    api!("user32", "CharToOemBuffA", char_to_oem_buff_a, 3),
];

include!(concat!(env!("OUT_DIR"), "/oem_table.rs"));

/// 写す向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    /// OEM から ANSI (OemToChar*)。
    ToChar,
    /// ANSI から OEM (CharToOem*)。
    ToOem,
}

/// 一バイトの写し。
///
/// # 契約
/// - 前: なし
/// - 拒む: 日本語の設定で、932 の先頭のバイトか文字の無いバイトなら `None`
/// - 後: 西欧の設定は実機の表の値。日本語の設定は 932 の表で読んで戻したバイト @test(the_oemchar_scenario_translated_matches_windows)
fn map(pages: CodePage, direction: Direction, byte: u8) -> Option<u8> {
    match pages {
        CodePage::Western => {
            let table = match direction {
                Direction::ToChar => &OEM_TO_CHAR,
                Direction::ToOem => &CHAR_TO_OEM,
            };
            table.get(usize::from(byte)).copied()
        }
        CodePage::Japanese => {
            if cp932::is_lead(byte) {
                return None;
            }
            let (unit, _) = cp932::decode_one(byte, &[], Invalid::Fail).ok()?;
            match cp932::encode(unit, false) {
                Encoded::One(back) => Some(back),
                Encoded::Two(_, _) | Encoded::Default => None,
            }
        }
    }
}

/// 元の全てのバイトを写す。
///
/// # 契約
/// - 前: なし
/// - 拒む: 写せないバイトがあれば `Unsupported`
/// - 後: 元と同じ長さの写したバイト @test(the_oemchar_scenario_translated_matches_windows)
fn map_all(api: &'static str, pages: CodePage, direction: Direction, bytes: &[u8]) -> Result<Vec<u8>, End> {
    let mut out = Vec::with_capacity(bytes.len());
    for byte in bytes {
        match map(pages, direction, *byte) {
            Some(mapped) => out.push(mapped),
            None => return Err(unsupported(api, "日本語の設定の、932 の二バイトの文字か文字の無いバイト")),
        }
    }
    Ok(out)
}

/// 元の終わりの 0 までのバイト (0 を含む)。読めなければ `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めなければ `None`
/// - 後: `from` から終わりの 0 まで (0 を含む)
/// - 変える: mem
/// - 失敗: 変えうる mem — 読むために書き換えられる形で借りる。ゲストの状態は変えない
fn terminated(mem: &mut Memory<'_>, from: u32) -> Option<Vec<u8>> {
    let mut bytes = mem.read_c_string(Va::new(from), usize::MAX).ok().flatten()?;
    bytes.push(0);
    Some(bytes)
}

/// 元の `length` バイト。読めなければ `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めなければ `None`
/// - 後: `from` からの `length` バイト
/// - 変える: mem
/// - 失敗: 変えうる mem — 読むために書き換えられる形で借りる。ゲストの状態は変えない
fn counted(mem: &mut Memory<'_>, from: u32, length: u32) -> Option<Vec<u8>> {
    let mut bytes = vec![0; crate::guest::host_len(length)];
    mem.read(Va::new(from), &mut bytes).ok()?;
    Some(bytes)
}

/// 先が元の中 (元より後ろ) を指すか (Windows は 1 バイトずつ写すので、写した文字を元として読み直す)。
///
/// # 契約
/// - 前: なし
/// - 後: `from` < `to` < `from` + `len` なら真
fn reads_back(from: u32, len: usize, to: u32) -> bool {
    let end = u64::from(from).saturating_add(u64::try_from(len).unwrap_or(u64::MAX));
    from < to && u64::from(to) < end
}

/// 写す元の長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Span {
    /// 終わりの 0 まで (OemToCharA・CharToOemA)。
    Terminated,
    /// ちょうどこのバイト数 (OemToCharBuffA・CharToOemBuffA)。
    Counted(u32),
}

/// 四つの関数の共通の写し。
///
/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機と同じ答えと先の内容。最後のエラーは変えない @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 写したバイトを書けなければ止める
fn convert(api: &'static str, direction: Direction, span: Span, win: &Windows, env: &mut Env<'_>, [from, to]: [u32; 2]) -> Result<Reply, End> {
    if from == 0 || to == 0 {
        return match span {
            Span::Terminated => Ok(Reply::Return(FALSE)),
            Span::Counted(_) => Err(unsupported(api, "実機で測っていない NULL の元か先")),
        };
    }
    let read = env.mem(win.process, |mem| match span {
        Span::Terminated => terminated(mem, from),
        Span::Counted(length) => counted(mem, from, length),
    })?;
    let Some(bytes) = read else {
        return Err(unsupported(api, "読めない・書けないメモリ"));
    };
    if reads_back(from, bytes.len(), to) {
        return Err(unsupported(api, "元の中の後ろの先 (Windows は access violation)"));
    }
    let mapped = map_all(api, win.code_page, direction, &bytes)?;
    if env.mem(win.process, |mem| mem.write(Va::new(to), &mapped))?.is_err() {
        return Err(unsupported(api, "読めない・書けないメモリ"));
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の OemToCharA と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 写したバイトを書けなければ止める
fn oem_to_char_a(win: &mut Windows, env: &mut Env<'_>, _: At, [from, to]: [u32; 2]) -> Result<Reply, End> {
    convert("OemToCharA", Direction::ToChar, Span::Terminated, win, env, [from, to])
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharToOemA と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 写したバイトを書けなければ止める
fn char_to_oem_a(win: &mut Windows, env: &mut Env<'_>, _: At, [from, to]: [u32; 2]) -> Result<Reply, End> {
    convert("CharToOemA", Direction::ToOem, Span::Terminated, win, env, [from, to])
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の OemToCharBuffA と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 写したバイトを書けなければ止める
fn oem_to_char_buff_a(win: &mut Windows, env: &mut Env<'_>, _: At, [from, to, length]: [u32; 3]) -> Result<Reply, End> {
    convert("OemToCharBuffA", Direction::ToChar, Span::Counted(length), win, env, [from, to])
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharToOemBuffA と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 写したバイトを書けなければ止める
fn char_to_oem_buff_a(win: &mut Windows, env: &mut Env<'_>, _: At, [from, to, length]: [u32; 3]) -> Result<Reply, End> {
    convert("CharToOemBuffA", Direction::ToOem, Span::Counted(length), win, env, [from, to])
}

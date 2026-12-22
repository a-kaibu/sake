//! 文字の種類の表 (ScriptGetProperties)・数字の置き換え (ScriptRecordDigitSubstitution)・フォントの文字
//! (ScriptGetFontProperties) と SCRIPT_CACHE (ScriptFreeCache)。
//!
//! 答えは Windows 実機 (guest/dxfont.golden、日本語版は guest/dxfont.ja-golden) で測った。文字の種類の表とフォントごとの値は
//! build.rs がその出力から作る (build/dxfont.rs)。

use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Usp10Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::{Reply, state};

use super::Usp10;
use super::needs;

include!(concat!(env!("OUT_DIR"), "/scripts_table.rs"));

/// 実装している関数。
pub static APIS: [Api; 4] = [
    api!(Usp10, "ScriptFreeCache", script_free_cache),
    api!(Usp10, "ScriptGetFontProperties", script_get_font_properties),
    api!(Usp10, "ScriptGetProperties", script_get_properties),
    api!(Usp10, "ScriptRecordDigitSubstitution", script_record_digit_substitution),
];

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// SCRIPT_FONTPROPERTIES の大きさ (cBytes の値)。
const FONT_PROPERTIES_SIZE: u32 = 16;
/// SCRIPT_CACHE の区画の大きさ。
const CACHE_CELL: u32 = 16;

/// 領域の中の置き場所: 種類ごとの SCRIPT_PROPERTIES へのポインタの並びは先頭、その後に SCRIPT_PROPERTIES の並び、
/// 残りが SCRIPT_CACHE の区画。
///
/// # 契約
/// - 後: (SCRIPT_PROPERTIES の並びの始まり、SCRIPT_CACHE の区画の始まり) の領域の先頭からの位置。どちらも並びの長さで決まる @kani(usp10_layout_fits)
///
/// 篩型で絞らない: 表の長さで決まる値 (範囲は usp10_layout_fits が確かめる)
#[flux_rs::sig(fn() -> (u32, u32))]
pub(super) const fn layout() -> (u32, u32) {
    const RECORDS: u32 = SCRIPT_COUNT * 4;
    const CELLS: u32 = (SCRIPT_COUNT * 12).next_multiple_of(CACHE_CELL);
    (RECORDS, CELLS)
}

/// 領域の先頭。最初に要ったときに確保し、文字の種類の表を書く。
///
/// # 契約
/// - 拒む: 確保できないか書けなければ `End`
/// - 後: 領域の先頭の番地。二度目からは同じ番地 @test(sake::guests dxfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保か書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>) -> Result<u32, End>)]
fn tables(ctx: &mut Ctx<'_, '_, Usp10>) -> Result<u32, End> {
    if let Some(base) = ctx.dll().tables {
        return Ok(base);
    }
    let base = needs::allocate_tables(ctx)?.get();
    let (records, _) = layout();
    let first = base.checked_add(records).ok_or(state("文字の種類の表の番地"))?;
    // 組ごとの番地の並びの後ろに、組の二語の並び。
    let mut bytes = Vec::new();
    for (at, _) in (first..).step_by(8).zip(SCRIPTS) {
        bytes.extend(at.to_le_bytes());
    }
    for word in SCRIPTS.iter().flatten() {
        bytes.extend(word.to_le_bytes());
    }
    if abi::write_bytes(ctx.process(), ctx.env(), Va::new(base), &bytes).or_fault()?.is_err() {
        return Err(state("確保した文字の種類の表へ書けない"));
    }
    ctx.dll_mut().tables = Some(base);
    Ok(base)
}

/// `words` を `out` へ書く。
///
/// # 契約
/// - 拒む: 書けなければ `Unsupported` (測っていない)
/// - 後: `out` からの語が `words`
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32, &[u32]) -> Result<(), End>)]
fn put(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, out: u32, words: &[u32]) -> Result<(), End> {
    let bytes = crate::guest::le_bytes(words);
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_fault()?.map_err(|_| unsupported(api, Usp10Case::UnwritableOut))
}

/// `addr` の一語。
///
/// # 契約
/// - 拒む: 読めなければ `Unsupported` (測っていない)
/// - 後: `addr` の一語
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32) -> Result<u32, End>)]
fn word(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, addr: u32) -> Result<u32, End> {
    let mut bytes = [0u8; 4];
    match abi::read_into(ctx.process(), ctx.env(), Va::new(addr), &mut bytes).or_fault()? {
        Ok(()) => Ok(u32::from_le_bytes(bytes)),
        Err(_) => Err(unsupported(api, Usp10Case::UnreadableArgs)),
    }
}

/// ScriptGetProperties: 文字の種類ごとの SCRIPT_PROPERTIES へのポインタの並びと、その数。
///
/// # 契約
/// - 拒む: 書けない出力先なら `Unsupported`
/// - 後: どちらの出力先も NULL なら E_INVALIDARG。NULL でない出力先に、並びの番地 (呼ぶ度に同じ) と数 225 を書いて S_OK。最後のエラーは変えない @test(sake::guests dxfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を置くか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (u32, u32)) -> Result<Reply, End>)]
fn script_get_properties(ctx: &mut Ctx<'_, '_, Usp10>, (out, count): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ScriptGetProperties";
    if out == 0 && count == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if out != 0 {
        let base = tables(ctx)?;
        put(ctx, API, out, &[base])?;
    }
    if count != 0 {
        put(ctx, API, count, &[SCRIPT_COUNT])?;
    }
    Ok(Reply::Return(S_OK))
}

/// ロケール `locale` の数字の置き換え (SCRIPT_DIGITSUBSTITUTE の二語)。
///
/// 下の 16 ビットは国の数字の言語 (英語)、上の 16 ビットは伝統の数字の言語 (ロケールの主の言語)、次の語は置き換えない (1)。
/// LOCALE_USER_DEFAULT (0x400) は使う人のロケール (932 の機械は 0x411、1252 の機械は 0x409) と同じ。
///
/// # 契約
/// - 拒む: 0x400・0x409・0x411 の他は測っていないので `None`
/// - 後: 主の言語を上に、英語を下に持つ語と、1 @kani(usp10_digit_substitution) @test(sake::guests dxfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: ロケールはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, CodePage) -> Option<[u32; 2]>)]
pub(super) const fn digit_substitution(locale: u32, code_page: CodePage) -> Option<[u32; 2]> {
    const ENGLISH: u32 = 0x0009_0009;
    const JAPANESE: u32 = 0x0011_0009;
    match (locale, code_page) {
        (0x400, CodePage::Japanese) | (0x411, _) => Some([JAPANESE, 1]),
        (0x400, CodePage::Western) | (0x409, _) => Some([ENGLISH, 1]),
        _ => None,
    }
}

/// ScriptRecordDigitSubstitution: ロケールの数字の置き換えの設定を読む。
///
/// # 契約
/// - 拒む: 測っていないロケール ([`digit_substitution`])、書けない出力先なら `Unsupported`
/// - 後: 出力先が NULL なら E_INVALIDARG。他は [`digit_substitution`] の二語を書いて最後のエラーを 0 にし、S_OK @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests dxfont_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (u32, u32)) -> Result<Reply, End>)]
fn script_record_digit_substitution(ctx: &mut Ctx<'_, '_, Usp10>, (locale, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ScriptRecordDigitSubstitution";
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let words = digit_substitution(locale, ctx.core().code_page).ok_or(unsupported(API, Usp10Case::OtherLocale))?;
    put(ctx, API, out, &words)?;
    ctx.fail(WinError::SUCCESS, S_OK)
}

/// SCRIPT_CACHE の空いた区画の番地。
///
/// # 契約
/// - 拒む: 領域に空きが無ければ `Unsupported`
/// - 後: 使っていない最初の区画の番地 @test(sake::guests dxfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を確保する途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (領域の中を数えるだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str) -> Result<u32, End>)]
fn free_cell(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str) -> Result<u32, End> {
    let base = tables(ctx)?;
    let (_, cells) = layout();
    (cells..crate::guest::GRANULE)
        .step_by(16)
        .filter_map(|at| base.checked_add(at))
        .find(|cell| !ctx.dll().caches.contains_key(cell))
        .ok_or(unsupported(api, Usp10Case::CachesRunOut))
}

/// ScriptGetFontProperties: 空白・既定・無効・伸ばしの文字のグリフの番号と、伸ばしの最小の幅。
///
/// # 契約
/// - 拒む: NULL か読めない SCRIPT_CACHE の場所と構造、作っていない SCRIPT_CACHE、空の SCRIPT_CACHE と NULL の DC、測っていないフォント、書けない出力先なら `Unsupported`
/// - 後: 最後のエラーを 0 にする。空の SCRIPT_CACHE は DC のフォントで作って書く (作ってあれば DC を見ない)。cBytes が 16 でなければ構造に触れずに E_INVALIDARG、16 なら残りの 12 バイトを書いて S_OK @test(sake::guests dxfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (u32, u32, u32)) -> Result<Reply, End>)]
fn script_get_font_properties(ctx: &mut Ctx<'_, '_, Usp10>, (dc, cache, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ScriptGetFontProperties";
    let known = word(ctx, API, cache)?;
    let size = word(ctx, API, out)?;
    let font = if known != 0 {
        *ctx.dll().caches.get(&known).ok_or(unsupported(API, Usp10Case::UnknownCache))?
    } else {
        if dc == 0 {
            return Err(unsupported(API, Usp10Case::MissingDcWithoutCache));
        }
        let font = needs::measured_font(ctx, dc).ok_or(unsupported(API, Usp10Case::UnmeasuredFont))?;
        let cell = free_cell(ctx, API)?;
        put(ctx, API, cache, &[cell])?;
        ctx.dll_mut().caches.insert(cell, font);
        font
    };
    if size != FONT_PROPERTIES_SIZE {
        return ctx.fail(WinError::SUCCESS, E_INVALIDARG);
    }
    let words = out.checked_add(4).ok_or(unsupported(API, Usp10Case::UnwritableOut))?;
    put(ctx, API, words, &font.properties)?;
    ctx.fail(WinError::SUCCESS, S_OK)
}

/// ScriptFreeCache: SCRIPT_CACHE を手放して NULL にする。
///
/// # 契約
/// - 拒む: NULL か読めない場所、作っていない SCRIPT_CACHE、書けない場所なら `Unsupported`
/// - 後: 空の SCRIPT_CACHE でも S_OK で最後のエラーを 0 にする。作ってあれば手放して場所を 0 にする @test(sake::guests dxfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手放した後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (u32,)) -> Result<Reply, End>)]
fn script_free_cache(ctx: &mut Ctx<'_, '_, Usp10>, (cache,): (u32,)) -> Result<Reply, End> {
    const API: &str = "ScriptFreeCache";
    let known = word(ctx, API, cache)?;
    if known != 0 {
        if ctx.dll_mut().caches.remove(&known).is_none() {
            return Err(unsupported(API, Usp10Case::UnknownCache));
        }
        put(ctx, API, cache, &[0])?;
    }
    ctx.fail(WinError::SUCCESS, S_OK)
}

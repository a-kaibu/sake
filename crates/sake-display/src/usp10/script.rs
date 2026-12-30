//! 文字の種類の表 (ScriptGetProperties)・数字の置き換え (ScriptRecordDigitSubstitution) と、表と SCRIPT_CACHE を置く領域。
//!
//! 答えは Windows 実機 (guest/dxfont.golden、日本語版は guest/dxfont.ja-golden) で測った。文字の種類の表とフォントごとの値は
//! build.rs がその出力から作る (build/dxfont.rs)。

use sake_usp10_core::places::Base;
use sake::win::args::LocaleNumber;
use sake::end::End;
use sake::guest::Va;
use sake::win::portable::WordOut;
use sake::run::CodePage;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::usp10::cases::Usp10Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, state};

use super::Usp10;
use super::memory::{write_slot, write_words};
use super::needs;

include!(concat!(env!("OUT_DIR"), "/scripts_table.rs"));

/// 実装している関数。
pub static APIS: [Api; 2] = [
    api!(Usp10, "ScriptGetProperties", portable script_get_properties),
    api!(Usp10, "ScriptRecordDigitSubstitution", portable script_record_digit_substitution),
];

pub(super) use sake_usp10_core::places::SCRIPT_BITS;

/// S_OK。
pub(super) const S_OK: u32 = 0;
/// E_INVALIDARG。
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;
/// SCRIPT_CACHE の区画の大きさ。
const CACHE_CELL: u32 = 16;

/// 領域の中の置き場所。先頭は 32 ビットのプログラムへ見せる、種類ごとの SCRIPT_PROPERTIES へのポインタの並び。
pub(super) struct Layout {
    /// 64 ビットのプログラムへ見せるポインタの並び。
    pub(super) wide: u32,
    /// SCRIPT_PROPERTIES の並び。
    pub(super) records: u32,
    /// SCRIPT_CACHE の区画の始まり。
    pub(super) cells: u32,
}

/// 領域の中の置き場所。二つのポインタの並び、SCRIPT_PROPERTIES の並び、残りが SCRIPT_CACHE の区画。
///
/// # 契約
/// - 後: 領域の先頭からの位置。どれも並びの長さで決まる @kani(usp10_layout_fits)
pub(super) const fn layout() -> Layout {
    const WIDE: u32 = (SCRIPT_COUNT * 4).next_multiple_of(8);
    const RECORDS: u32 = WIDE + SCRIPT_COUNT * 8;
    const CELLS: u32 = (RECORDS + SCRIPT_COUNT * 8).next_multiple_of(CACHE_CELL);
    Layout { wide: WIDE, records: RECORDS, cells: CELLS }
}

/// 領域の先頭。最初に要ったときに確保し、文字の種類の表を書く。
///
/// # 契約
/// - 拒む: 確保できないか書けなければ `End`
/// - 後: 領域の先頭の番地。二度目からは同じ番地 @test(sake::guests dxfont::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Usp10>) -> Result<u32, End>)]
pub(super) fn tables(ctx: &mut Ctx<'_, '_, Usp10>) -> Result<u32, End> {
    if let Some(base) = ctx.dll().tables {
        return Ok(base);
    }
    let base = needs::allocate_tables(ctx)?.get();
    let Layout { wide, records, .. } = layout();
    let first = Base(base).offset(records).ok_or(state("文字の種類の表の番地"))?;
    // 組ごとの番地の並び (4 バイトと 8 バイト) の後ろに、組の二語の並び。
    let mut bytes = Vec::new();
    for (at, _) in (first..).step_by(8).zip(SCRIPTS) {
        bytes.extend(at.to_le_bytes());
    }
    bytes.resize(sake::guest::host_len(wide), 0);
    for (at, _) in (first..).step_by(8).zip(SCRIPTS) {
        bytes.extend(u64::from(at).to_le_bytes());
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

/// ScriptGetProperties: 文字の種類ごとの SCRIPT_PROPERTIES へのポインタの並びと、その数。
///
/// # 契約
/// - 拒む: 書けない出力先なら `Unsupported`
/// - 後: どちらの出力先も NULL なら E_INVALIDARG。NULL でない出力先に、並びの番地 (呼ぶ度に同じ) と数 225 を書いて S_OK。最後のエラーは変えない @test(sake::guests dxfont::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (WordOut, Va)) -> Result<Reply, End>)]
fn script_get_properties(ctx: &mut Ctx<'_, '_, Usp10>, (out, count): (WordOut, Va)) -> Result<Reply, End> {
    const API: &str = "ScriptGetProperties";
    if out.at().get() == 0 && count.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if out.at().get() != 0 {
        let base = tables(ctx)?;
        let table = if out.is_narrow() { base } else { Base(base).offset(layout().wide).ok_or(state("文字の種類の表の番地"))? };
        write_slot(ctx, API, out, table)?;
    }
    if count.get() != 0 {
        write_words(ctx, API, count.get(), &[SCRIPT_COUNT])?;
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
/// - 後: 出力先が NULL なら E_INVALIDARG。他は [`digit_substitution`] の二語を書いて最後のエラーを 0 にし、S_OK @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests japan::dxfont::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (LocaleNumber, Va)) -> Result<Reply, End>)]
fn script_record_digit_substitution(ctx: &mut Ctx<'_, '_, Usp10>, (locale, out): (LocaleNumber, Va)) -> Result<Reply, End> {
    const API: &str = "ScriptRecordDigitSubstitution";
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let words = digit_substitution(locale.0, ctx.core().code_page).ok_or(unsupported(API, Usp10Case::OtherLocale))?;
    write_words(ctx, API, out.get(), &words)?;
    ctx.fail(WinError::SUCCESS, S_OK)
}

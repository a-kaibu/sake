//! SAFEARRAY (oleaut32 の `SafeArray*`)。
//!
//! 全て Windows 実機 (guest/samake.golden・guest/sause.golden・guest/saown.golden) で測った。
//! - 記述は CoTaskMemAlloc の一つのブロックで、先頭の [`HIDDEN`] バイトに型 (記述のすぐ前の語) か IID を置き、その後ろに記述の
//!   [`HEAD`] バイトと、範囲 (数と下限) を次元の逆の順に並べる。データは別のブロックで、SafeArrayCreateVector だけは記述と同じ
//!   ブロックの範囲のすぐ後ろ。
//! - 確保か解放をした呼び出しは、成功すれば最後のエラーを 0 にする。他は最後のエラーを変えない。
//! - 錠のかかった配列は、放すのも作り直すのも DISP_E_ARRAYISLOCKED。

pub(crate) mod access;
pub(super) mod bytes;
pub(crate) mod copy;
pub(super) mod elements;
pub(crate) mod make;
pub(crate) mod redim;
pub(crate) mod release;

use sake::end::End;
use sake::win::step::{Guest, Halt, concluded};
use sake::guest::Va;
use sake::win::api::unsupported;
use sake_oleaut32_core::cases::Oleaut32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::Oleaut32;
use crate::needs::guest;

use super::answer::{DISP_E_ARRAYISLOCKED, E_INVALIDARG, E_OUTOFMEMORY, E_POINTER, E_UNEXPECTED, S_OK, Stop, after, bytes_at, failed, put, settled};

use sake_oleaut32_core::layout::{Bound, Owned};
use sake_oleaut32_core::safearray::{self as core, Fail};
pub(crate) use sake_oleaut32_core::safearray::Array;

/// core の途中の終わり `result` を、このクレートの終わり方にする。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、扱わない使い方と kome の失敗なら `End`
/// - 後: 値 @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Result<T, Fail>) -> Result<T, Stop>)]
pub(super) fn lift<T>(ctx: &mut Ctx<'_, '_, Oleaut32>, result: Result<T, Fail>) -> Result<T, Stop> {
    match result {
        Ok(value) => Ok(value),
        Err(Fail::Code(code)) => Err(failed(code)),
        Err(Fail::Halt(halt)) => Err(match concluded(ctx, "SAFEARRAY", Err(halt)) {
            Ok(reply) => Stop::Answer(reply),
            Err(end) => Stop::End(end),
        }),
    }
}

/// 番地 `at` の範囲 `count` 個。
///
/// # 契約
/// - 拒む: [`core::bounds_at`] の拒むもの
/// - 後: 数と下限の組 @test(sake::guests samake::the_default_host_matches_windows)
fn bounds_at(ctx: &mut Ctx<'_, '_, Oleaut32>, at: Va, count: u16) -> Result<Vec<Bound>, Stop> {
    let read = core::bounds_at(&mut guest(ctx), at, count);
    lift(ctx, read.map_err(Fail::Halt))
}

/// 番地 `at` の記述。
///
/// # 契約
/// - 拒む: [`Array::read`] の拒むもの
/// - 後: 記述の欄 @test(sake::guests sause::the_default_host_matches_windows)
fn read(ctx: &mut Ctx<'_, '_, Oleaut32>, at: u32, null: u32) -> Result<Array, Stop> {
    let read = Array::read(&mut guest(ctx), Va::new(at), null);
    lift(ctx, read)
}

/// 書き込み `write` をする。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え
/// - 後: 書いた @test(sake::guests sause::the_default_host_matches_windows)
fn written(ctx: &mut Ctx<'_, '_, Oleaut32>, write: impl FnOnce(&mut Guest<'_>) -> Result<(), Halt>) -> Result<(), Stop> {
    let done = write(&mut guest(ctx));
    lift(ctx, done.map_err(Fail::Halt))
}

/// 要素の持つ、放すもの。
///
/// # 契約
/// - 拒む: レコードの配列は `Unsupported`
/// - 後: [`Array::owned`] @test(sake::guests saown::the_default_host_matches_windows)
fn owned(ctx: &mut Ctx<'_, '_, Oleaut32>, array: Array) -> Result<Option<Owned>, Stop> {
    lift(ctx, array.owned().map_err(Fail::Halt))
}

/// 0 で埋めた `size` バイトのブロック。
///
/// # 契約
/// - 拒む: 取れなければ `None` で、最後のエラーは ERROR_NOT_ENOUGH_MEMORY
/// - 後: ブロックの先頭で、最後のエラーは 0 @test(sake::guests samake::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<Option<u32>, End>)]
fn block(ctx: &mut Ctx<'_, '_, Oleaut32>, size: u32) -> Result<Option<u32>, End> {
    let start = ctx.heap_alloc_zeroed(size)?;
    ctx.set_last_error(if start.is_some() { WinError::SUCCESS } else { WinError::NOT_ENOUGH_MEMORY })?;
    Ok(start)
}

/// ブロック `start` を放す。
///
/// # 契約
/// - 拒む: ヒープのブロックでなければ `api` の `Unsupported`、スレッド環境へ書けなければ `End`
/// - 後: 放して、最後のエラーは 0 @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<(), End>)]
fn free(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, start: u32) -> Result<(), End> {
    if !ctx.heap_free(start) {
        return Err(unsupported(api, Oleaut32Case::ArrayNotAllocated));
    }
    ctx.set_last_error(WinError::SUCCESS)
}

//! 大きさの決まった要素の動く配列 FDSA (序数 208 から 211 の `FDSA_Initialize`・`FDSA_Destroy`・`FDSA_InsertItem`・
//! `FDSA_DeleteItem`)。構造体は呼び手が持つ 16 バイト。
//!
//! Windows 実機 (guest/shlmisc.golden・shlmisc.ja-golden) で測った決まり:
//! - Initialize は、伸ばす数 (1 より小さければ 1) で初めの配列の数が割り切れなければ FALSE で何も書かない。割り切れれば初めの配列を 0
//!   で埋め、数 0 の構造体を書いて TRUE。構造体の伸ばす数と要素の大きさは 8 ビットに切る。
//! - InsertItem は、番号が数より大きければ終わりに、負なら入れずに -1。一杯なら伸ばす数だけ大きいヒープの配列 (増えた所は 0) に
//!   移してから入れ、入れた番号を返す。伸ばす数が 0 なら -1。
//! - DeleteItem は後ろを詰めて TRUE (終わりの要素の跡は残る)。番号が範囲の外なら FALSE。
//! - Destroy は、ヒープの配列なら返して FALSE、初めの配列のままなら TRUE。構造体は変えない。
//! - どれも最後のエラーを変えない。印だけがあってヒープの配列の番地が 0xFFFFFFFF の Destroy は、解放に失敗して TRUE と
//!   ERROR_INVALID_HANDLE。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::{DataLength, Index};
use crate::cases::ShlwapiCase;
use sake::win::ctx::Ctx;
use sake::win::env::abi::{self, Guest};
use sake::win::error::WinError;

use sake_shlwapi_core::fdsa::{Array, Insert, ON_HEAP, Shift, Start, started};

use super::Shlwapi;

/// 動く配列の関数。
pub static APIS: [Api; 4] = [
    api!(Shlwapi, "FDSA_DeleteItem", fdsa_delete_item),
    api!(Shlwapi, "FDSA_Destroy", fdsa_destroy),
    api!(Shlwapi, "FDSA_Initialize", fdsa_initialize),
    api!(Shlwapi, "FDSA_InsertItem", fdsa_insert_item),
];

/// 無い番号 (-1)。
const NOWHERE: u32 = u32::MAX;
/// 0xFF で埋めた構造体の配列の番地。
const FILLED: u32 = u32::MAX;

/// 配列の番地 `at` を読む。
///
/// # 契約
/// - 拒む: kome の失敗は `End`、読めない構造体はアクセス違反の答え
/// - 後: 構造体 @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
fn read(ctx: &mut Ctx<'_, '_, Shlwapi>, at: Va) -> Result<Result<Array, Reply>, End> {
    Ok(ctx.read_or_raise::<[u8; 16]>(at)?.map(Array::from_bytes))
}

/// `from` から `len` バイトを `to` へ写す (重なってもよい)。
///
/// # 契約
/// - 拒む: 触れられない配列は `Unsupported` (測っていない)、kome の失敗は `End`
/// - 後: `to` に写す前の `from` のバイト @test(sake::guests shlmisc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Shift) -> Result<(), End>)]
fn moved(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, Shift { from, to, len }: Shift) -> Result<(), End> {
    let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(from), sake::guest::host_len(len)).or_unsupported(api, ShlwapiCase::FdsaShape)?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(to), &bytes).or_unsupported(api, ShlwapiCase::FdsaShape)
}

/// FDSA_Initialize (呼び手の構造体と初めの配列から始める)。
///
/// # 契約
/// - 拒む: 初めの配列の大きさが負か 32 ビットに収まらないか、書けなければ `Unsupported` (Windows 自身が落ちる)。kome の失敗は `End`。書けない構造体はアクセス違反の答え
/// - 後: [`started`] の構造体を書き、初めの配列を 0 で埋めて TRUE。拒む数は何も書かずに FALSE @test(sake::guests shlmisc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (DataLength, DataLength, Va, Va, DataLength)) -> Result<Reply, End>)]
fn fdsa_initialize(ctx: &mut Ctx<'_, '_, Shlwapi>, (size, grow, at, items, count): (DataLength, DataLength, Va, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "FDSA_Initialize";
    let Some((array, zeroed)) = started(Start { size: size.0.cast_signed(), grow: grow.0.cast_signed(), items: items.get(), count: count.0.cast_signed() }) else { return Ok(Reply::Return(FALSE)) };
    let zeroed = zeroed.ok_or(unsupported(API, ShlwapiCase::FdsaShape))?;
    abi::write_bytes(ctx.process(), ctx.env(), items, &vec![0; sake::guest::host_len(zeroed)]).or_unsupported(API, ShlwapiCase::FdsaShape)?;
    Ok(match ctx.write_or_raise(at, &array.bytes())? {
        Ok(()) => Reply::Return(TRUE),
        Err(raise) => raise,
    })
}

/// FDSA_Destroy (ヒープの配列を返す)。
///
/// # 契約
/// - 拒む: 印のある、ヒープのブロックでない配列 (0xFFFFFFFF の他は測っていない) は `Unsupported`。kome の失敗は `End`、読めない構造体はアクセス違反の答え
/// - 後: 印があれば配列を返して FALSE、無ければ TRUE。0xFFFFFFFF の配列は TRUE で、最後のエラーは ERROR_INVALID_HANDLE @test(sake::guests shlmisc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn fdsa_destroy(ctx: &mut Ctx<'_, '_, Shlwapi>, (at,): (Va,)) -> Result<Reply, End> {
    let array = match read(ctx, at)? {
        Ok(array) => array,
        Err(raise) => return Ok(raise),
    };
    if array.flags & ON_HEAP == 0 {
        return Ok(Reply::Return(TRUE));
    }
    if array.items == FILLED {
        return ctx.fail(WinError::INVALID_HANDLE, TRUE);
    }
    if !ctx.heap_free(array.items) {
        return Err(unsupported("FDSA_Destroy", ShlwapiCase::FdsaForeignItems));
    }
    Ok(Reply::Return(FALSE))
}

/// FDSA_InsertItem (番号の所に要素を写して入れる)。
///
/// # 契約
/// - 拒む: [`Array::insert`] の拒む構造体、触れられない配列と要素、確保できない大きさは `Unsupported`。kome の失敗は `End`、読めない構造体はアクセス違反の答え
/// - 後: [`Array::insert`] の番号に要素を入れ、後ろを一つずらし、数を一つ増やして番号を返す。伸ばしたら配列はヒープにあり、増えた所は 0。入れないなら -1 @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 配列を移した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Index, Va)) -> Result<Reply, End>)]
fn fdsa_insert_item(ctx: &mut Ctx<'_, '_, Shlwapi>, (at, index, item): (Va, Index, Va)) -> Result<Reply, End> {
    const API: &str = "FDSA_InsertItem";
    let shape = unsupported(API, ShlwapiCase::FdsaShape);
    let mut array = match read(ctx, at)? {
        Ok(array) => array,
        Err(raise) => return Ok(raise),
    };
    let (index, capacity) = match array.insert(index.0.cast_signed()).ok_or(shape.clone())? {
        Insert::Refused => return Ok(Reply::Return(NOWHERE)),
        Insert::At { index, capacity } => (index, capacity),
    };
    let used = array.offset(array.count).ok_or(shape.clone())?;
    if capacity != array.capacity {
        let whole = array.offset(capacity).ok_or(shape.clone())?;
        let items = ctx.heap_alloc_zeroed(whole)?.ok_or(unsupported(API, ShlwapiCase::OutOfHeap))?;
        moved(ctx, API, Shift { from: array.items, to: items, len: used })?;
        if array.flags & ON_HEAP != 0 && !ctx.heap_free(array.items) {
            return Err(unsupported(API, ShlwapiCase::FdsaForeignItems));
        }
        array.items = items;
        array.capacity = capacity;
        array.flags |= ON_HEAP;
    }
    let opening = array.opening(index).ok_or(shape.clone())?;
    moved(ctx, API, opening)?;
    moved(ctx, API, Shift { from: item.get(), to: opening.from, len: u32::from(array.size) })?;
    array.count = array.count.checked_add(1).ok_or(shape)?;
    Ok(match ctx.write_or_raise(at, &array.bytes())? {
        Ok(()) => Reply::Return(index.cast_unsigned()),
        Err(raise) => raise,
    })
}

/// FDSA_DeleteItem (番号の要素を消し、後ろを詰める)。
///
/// # 契約
/// - 拒む: 触れられない配列は `Unsupported`。kome の失敗は `End`、読めない構造体はアクセス違反の答え
/// - 後: [`Array::holds`] の番号なら後ろを一つ前へ写し、数を一つ減らして TRUE (終わりの要素の跡は残る)。他は FALSE @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 詰めた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Index)) -> Result<Reply, End>)]
fn fdsa_delete_item(ctx: &mut Ctx<'_, '_, Shlwapi>, (at, index): (Va, Index)) -> Result<Reply, End> {
    const API: &str = "FDSA_DeleteItem";
    let shape = unsupported(API, ShlwapiCase::FdsaShape);
    let mut array = match read(ctx, at)? {
        Ok(array) => array,
        Err(raise) => return Ok(raise),
    };
    if !array.holds(index.0.cast_signed()) {
        return Ok(Reply::Return(FALSE));
    }
    let closing = array.closing(index.0.cast_signed()).ok_or(shape)?;
    moved(ctx, API, closing)?;
    array.count = array.count.saturating_sub(1);
    Ok(match ctx.write_or_raise(at, &array.bytes())? {
        Ok(()) => Reply::Return(TRUE),
        Err(raise) => raise,
    })
}

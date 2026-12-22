//! SAFEARRAY を放す関数。どれも NULL は何もせず S_OK。
//!
//! - 自分のものでない配列 (FADF_AUTO・STATIC・EMBEDDED) は、データも記述も放さない。STATIC はデータを 0 で埋める。
//! - 記述と同じブロックのデータは、番地と FADF_CREATEVECTOR を消すだけ。
//! - SafeArrayDestroyDescriptor は、旗もデータも見ずに記述を放す。

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::oleaut32::Oleaut32;

use super::layout::{BORROWED, CREATE_VECTOR, STATIC, size};
use super::{Array, DISP_E_ARRAYISLOCKED, HIDDEN, S_OK, Stop, bounds_at, failed, free, put, settled};

/// 配列を放す関数。
pub static APIS: [Api; 3] = [
    api!(Oleaut32, "SafeArrayDestroy", safe_array_destroy),
    api!(Oleaut32, "SafeArrayDestroyData", safe_array_destroy_data),
    api!(Oleaut32, "SafeArrayDestroyDescriptor", safe_array_destroy_descriptor),
];

/// 番地 `array` の、錠のかかっていない配列。
///
/// # 契約
/// - 拒む: NULL は S_OK、錠がかかっていれば DISP_E_ARRAYISLOCKED の答え。kome の失敗なら `End`
/// - 後: 記述の欄 @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<Array, Stop>)]
fn unlocked(ctx: &mut Ctx<'_, '_, Oleaut32>, array: u32) -> Result<Array, Stop> {
    let array = Array::read(ctx, array, S_OK)?;
    if array.locks == 0 { Ok(array) } else { Err(failed(DISP_E_ARRAYISLOCKED)) }
}

/// 配列 `array` のデータを放す。
///
/// # 契約
/// - 拒む: 放すものを持つ要素が在れば `api` の `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Array) -> Result<(), Stop>)]
fn release_data(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, array: Array) -> Result<(), Stop> {
    if array.data == 0 {
        return Ok(());
    }
    let bounds = bounds_at(ctx, array.bounds(), array.dims)?;
    let bytes = size(array.element, &bounds).unwrap_or(u32::MAX);
    array.check_empty(ctx, api, 0, bytes)?;
    if array.has(STATIC) {
        return put(ctx, Va::new(array.data), &vec![0; host_len(bytes)]);
    }
    if array.has(BORROWED) {
        return Ok(());
    }
    if array.has(CREATE_VECTOR) {
        array.set_features(ctx, array.features & !CREATE_VECTOR)?;
    } else {
        free(ctx, api, array.data)?;
    }
    array.set_data(ctx, 0)
}

/// 番地 `array` の配列のデータを放し、`whole` なら自分のものの記述も放す。
///
/// # 契約
/// - 拒む: NULL は S_OK、錠がかかっていれば DISP_E_ARRAYISLOCKED の答え。放すものを持つ要素が在れば `api` の `Unsupported`、kome の失敗なら `End`
/// - 後: S_OK @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — データを放した後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32, bool) -> Result<u32, Stop>)]
fn destroy(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, array: u32, whole: bool) -> Result<u32, Stop> {
    let array = unlocked(ctx, array)?;
    release_data(ctx, api, array)?;
    if whole && !array.has(BORROWED) {
        free(ctx, api, array.at.wrapping_sub(HIDDEN))?;
    }
    Ok(S_OK)
}

/// 番地 `array` の記述だけを放す。
///
/// # 契約
/// - 拒む: NULL は S_OK、錠がかかっていれば DISP_E_ARRAYISLOCKED の答え。kome の失敗なら `End`
/// - 後: S_OK @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<u32, Stop>)]
fn forget(ctx: &mut Ctx<'_, '_, Oleaut32>, array: u32) -> Result<u32, Stop> {
    let array = unlocked(ctx, array)?;
    free(ctx, "SafeArrayDestroyDescriptor", array.at.wrapping_sub(HIDDEN))?;
    Ok(S_OK)
}

/// `SafeArrayDestroy(配列)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 記述も放す [`destroy`] @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32,)) -> Result<Reply, End>)]
fn safe_array_destroy(ctx: &mut Ctx<'_, '_, Oleaut32>, (array,): (u32,)) -> Result<Reply, End> {
    settled(destroy(ctx, "SafeArrayDestroy", array, true))
}

/// `SafeArrayDestroyData(配列)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: データだけの [`destroy`] @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32,)) -> Result<Reply, End>)]
fn safe_array_destroy_data(ctx: &mut Ctx<'_, '_, Oleaut32>, (array,): (u32,)) -> Result<Reply, End> {
    settled(destroy(ctx, "SafeArrayDestroyData", array, false))
}

/// `SafeArrayDestroyDescriptor(配列)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`forget`] @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32,)) -> Result<Reply, End>)]
fn safe_array_destroy_descriptor(ctx: &mut Ctx<'_, '_, Oleaut32>, (array,): (u32,)) -> Result<Reply, End> {
    settled(forget(ctx, array))
}

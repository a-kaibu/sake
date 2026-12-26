//! SAFEARRAY を放す関数。どれも NULL は何もせず S_OK。
//!
//! - 要素の持つもの (BSTR・オブジェクト・VARIANT) は、番地の順に放す。知らない種類の VARIANT と錠のかかった配列の VARIANT は、そのまま残す。
//! - 自分のものでない配列 (FADF_AUTO・STATIC・EMBEDDED) は、データも記述も放さない。STATIC はデータを 0 で埋める。
//! - 記述と同じブロックのデータは、番地と FADF_CREATEVECTOR を消すだけ。
//! - SafeArrayDestroyDescriptor は、旗もデータも見ずに記述を放す。

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use crate::Oleaut32;
use crate::work::{Called, Op, Errand, start};

use sake_oleaut32_core::descriptor::{Elements, Job, detached};
use sake_oleaut32_core::layout::{BORROWED, CREATE_VECTOR, STATIC, size};
use sake_oleaut32_core::descriptor::HIDDEN;
use super::{Array, DISP_E_ARRAYISLOCKED, E_INVALIDARG, S_OK, Stop, bounds_at, failed, free, put, settled};

/// 配列を放す関数。
pub static APIS: [Api; 3] = [
    api!(Oleaut32, "SafeArrayDestroy", safe_array_destroy),
    api!(Oleaut32, "SafeArrayDestroyData", safe_array_destroy_data),
    api!(Oleaut32, "SafeArrayDestroyDescriptor", safe_array_destroy_descriptor),
];

/// 番地 `array` の、錠のかかっていない配列。
///
/// # 契約
/// - 拒む: NULL なら `None`、錠がかかっていれば DISP_E_ARRAYISLOCKED の答え。kome の失敗なら `End`
/// - 後: 記述の欄 @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<Option<Array>, Stop>)]
fn unlocked(ctx: &mut Ctx<'_, '_, Oleaut32>, array: u32) -> Result<Option<Array>, Stop> {
    if array == 0 {
        return Ok(None);
    }
    let array = Array::read(ctx, array, E_INVALIDARG)?;
    if array.locks == 0 { Ok(Some(array)) } else { Err(failed(DISP_E_ARRAYISLOCKED)) }
}

/// 番地 `array` の配列に錠がかかっているか。NULL は偽。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 錠の数が 0 でなければ真 @test(sake::guests varhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<bool, Stop>)]
pub(crate) fn locked(ctx: &mut Ctx<'_, '_, Oleaut32>, array: u32) -> Result<bool, Stop> {
    Ok(array != 0 && Array::read(ctx, array, E_INVALIDARG)?.locks != 0)
}

/// 番地 `array` の配列のデータを、要素の持つものと共に放し、`whole` なら自分のものの記述も放す手順を積む。
///
/// # 契約
/// - 拒む: 錠がかかっていれば DISP_E_ARRAYISLOCKED の答え。レコードの配列は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL は何もしない。要素は番地の順に放す (自分のものでない配列も)。他の規則はこのファイルの先頭 @test(sake::guests sause::the_default_host_matches_windows) @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, bool) -> Result<(), Stop>)]
pub(crate) fn destroy(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, array: u32, whole: bool) -> Result<(), Stop> {
    let Some(array) = unlocked(ctx, array)? else { return Ok(()) };
    let bounds = bounds_at(ctx, array.bounds(), array.dims)?;
    let bytes = if array.data == 0 { 0 } else { size(array.element, &bounds).absent(Absent::OutOfRange, u32::MAX) };
    work.next(&[Op::Finish { array, bytes, whole }]);
    if bytes != 0 && let Some(owned) = array.owned(work.api())? {
        work.next(&[Op::Elements(Elements::new(owned, array.stored(), 0..bytes, Job::Drop))]);
    }
    Ok(())
}

/// 要素を放し終えた配列 `array` の `bytes` バイトのデータを放し、`whole` なら自分のものの記述も放す。
///
/// # 契約
/// - 拒む: 割り当て器のブロックでなければ `api` の `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — データを放した後で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Array, u32, bool) -> Result<(), Stop>)]
pub(crate) fn finish(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, array: Array, bytes: u32, whole: bool) -> Result<(), Stop> {
    if array.has(STATIC) && array.data != 0 {
        put(ctx, Va::new(array.data), &vec![0; host_len(bytes)])?;
    }
    if array.has(BORROWED) {
        return Ok(());
    }
    if array.data != 0 {
        if array.has(CREATE_VECTOR) {
            array.set_features(ctx, detached(array.features))?;
        } else {
            free(ctx, api, array.data)?;
        }
        array.set_data(ctx, 0)?;
    }
    if whole {
        free(ctx, api, array.at.wrapping_sub(HIDDEN))?;
    }
    Ok(())
}

/// 番地 `array` の配列の錠を一つ外す (錠をかけた関数の後始末)。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 錠の数を一つ減らした @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<(), Stop>)]
pub(crate) fn unlock(ctx: &mut Ctx<'_, '_, Oleaut32>, array: u32) -> Result<(), Stop> {
    let array = Array::read(ctx, array, E_INVALIDARG)?;
    array.set_locks(ctx, array.locks.saturating_sub(1))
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
    let Some(array) = unlocked(ctx, array)? else { return Ok(S_OK) };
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
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va,)) -> Result<Reply, End>)]
fn safe_array_destroy(ctx: &mut Ctx<'_, '_, Oleaut32>, (array,): (Va,)) -> Result<Reply, End> {
    let mut work = Errand::new(Called::SafeArrayDestroy);
    let first = destroy(ctx, &mut work, array.get(), true);
    start(ctx, work, first)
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
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va,)) -> Result<Reply, End>)]
fn safe_array_destroy_data(ctx: &mut Ctx<'_, '_, Oleaut32>, (array,): (Va,)) -> Result<Reply, End> {
    let mut work = Errand::new(Called::SafeArrayDestroyData);
    let first = destroy(ctx, &mut work, array.get(), false);
    start(ctx, work, first)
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
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va,)) -> Result<Reply, End>)]
fn safe_array_destroy_descriptor(ctx: &mut Ctx<'_, '_, Oleaut32>, (array,): (Va,)) -> Result<Reply, End> {
    settled(forget(ctx, array.get()))
}

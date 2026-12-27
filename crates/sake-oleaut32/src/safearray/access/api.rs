//! SafeArray の要素へのアクセスの API。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::Number;
use sake::win::ctx::Ctx;
use crate::work::{Called, Errand, start};
use crate::Oleaut32;
use crate::safearray::{Array, S_OK, settled};
use super::{access, edge, load, lock, point, store, type_of, unlock};

/// `SafeArrayAccessData(配列, 出力)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`access`] @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn safe_array_access_data(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, out): (Va, Va)) -> Result<Reply, End> {
    settled(access(ctx, array.get(), out.get()))
}

/// `SafeArrayGetDim(配列)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 次元の数。NULL は 0 @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va,)) -> Result<Reply, End>)]
pub(super) fn safe_array_get_dim(ctx: &mut Ctx<'_, '_, Oleaut32>, (array,): (Va,)) -> Result<Reply, End> {
    settled(Array::read(ctx, array.get(), 0).map(|array| u32::from(array.dims)))
}

/// `SafeArrayGetElement(配列, 添字, 値)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`load`] @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn safe_array_get_element(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, indices, value): (Va, Va, Va)) -> Result<Reply, End> {
    let mut work = Errand::new(Called::SafeArrayGetElement);
    let first = load(ctx, &mut work, array.get(), indices.get(), value.get());
    start(ctx, work, first)
}

/// `SafeArrayGetElemsize(配列)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 要素の大きさ。NULL は 0 @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va,)) -> Result<Reply, End>)]
pub(super) fn safe_array_get_elemsize(ctx: &mut Ctx<'_, '_, Oleaut32>, (array,): (Va,)) -> Result<Reply, End> {
    settled(Array::read(ctx, array.get(), 0).map(|array| array.element))
}

/// `SafeArrayGetLBound(配列, 次元, 出力)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 下限の [`edge`] @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Number, Va)) -> Result<Reply, End>)]
pub(super) fn safe_array_get_lbound(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, dim, out): (Va, Number, Va)) -> Result<Reply, End> {
    settled(edge(ctx, array.get(), dim.0, out.get(), false))
}

/// `SafeArrayGetUBound(配列, 次元, 出力)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 上限の [`edge`] @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Number, Va)) -> Result<Reply, End>)]
pub(super) fn safe_array_get_ubound(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, dim, out): (Va, Number, Va)) -> Result<Reply, End> {
    settled(edge(ctx, array.get(), dim.0, out.get(), true))
}

/// `SafeArrayGetVartype(配列, 出力)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`type_of`] @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn safe_array_get_vartype(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, out): (Va, Va)) -> Result<Reply, End> {
    settled(type_of(ctx, array.get(), out.get()))
}

/// `SafeArrayLock(配列)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`lock`] して S_OK @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va,)) -> Result<Reply, End>)]
pub(super) fn safe_array_lock(ctx: &mut Ctx<'_, '_, Oleaut32>, (array,): (Va,)) -> Result<Reply, End> {
    settled(lock(ctx, array.get()).map(|_| S_OK))
}

/// `SafeArrayPtrOfIndex(配列, 添字, 出力)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`point`] @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn safe_array_ptr_of_index(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, indices, out): (Va, Va, Va)) -> Result<Reply, End> {
    settled(point(ctx, array.get(), indices.get(), out.get()))
}

/// `SafeArrayPutElement(配列, 添字, 値)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`store`] @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn safe_array_put_element(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, indices, value): (Va, Va, Va)) -> Result<Reply, End> {
    let mut work = Errand::new(Called::SafeArrayPutElement);
    let first = store(ctx, &mut work, array.get(), indices.get(), value.get());
    start(ctx, work, first)
}

/// `SafeArrayUnlock(配列)` と `SafeArrayUnaccessData(配列)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`unlock`] @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va,)) -> Result<Reply, End>)]
pub(super) fn safe_array_unlock(ctx: &mut Ctx<'_, '_, Oleaut32>, (array,): (Va,)) -> Result<Reply, End> {
    settled(unlock(ctx, array.get()))
}

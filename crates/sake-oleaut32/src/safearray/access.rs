//! SAFEARRAY の範囲・錠・要素の関数の行と、要素の読み書き。次元・範囲・型・錠・要素の番地の処理と決まりは
//! [`sake_oleaut32_core::safearray::calls`]。
//!
//! - SafeArrayPutElement と SafeArrayGetElement は、間だけ錠をかける。かけられなければ E_UNEXPECTED で、SafeArrayGetElement はそのとき
//!   錠の数を一つ減らす。
//! - データの無い配列の要素は、添字を見ずに E_INVALIDARG。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_oleaut32_core::layout::Owned;
use sake_oleaut32_core::safearray::calls::{
    MOST_LOCKS, safe_array_access_data, safe_array_get_dim, safe_array_get_elemsize, safe_array_get_lbound, safe_array_get_ubound,
    safe_array_get_vartype, safe_array_lock, safe_array_ptr_of_index, safe_array_unlock,
};

use super::elements::text;
use super::{Array, E_INVALIDARG, E_UNEXPECTED, Stop, bytes_at, failed, lift, owned, put, read, written};
use crate::answer::word_at;
use crate::needs::guest;
use crate::work::{Called, Errand, Op, start};
use crate::{Oleaut32, bstr, variant};

/// 範囲・錠・要素の関数。
pub static APIS: [Api; 12] = [
    api!(Oleaut32, "SafeArrayAccessData", narrow pure(guest) safe_array_access_data),
    api!(Oleaut32, "SafeArrayGetDim", narrow pure(guest) safe_array_get_dim),
    api!(Oleaut32, "SafeArrayGetElement", safe_array_get_element),
    api!(Oleaut32, "SafeArrayGetElemsize", narrow pure(guest) safe_array_get_elemsize),
    api!(Oleaut32, "SafeArrayGetLBound", narrow pure(guest) safe_array_get_lbound),
    api!(Oleaut32, "SafeArrayGetUBound", narrow pure(guest) safe_array_get_ubound),
    api!(Oleaut32, "SafeArrayGetVartype", narrow pure(guest) safe_array_get_vartype),
    api!(Oleaut32, "SafeArrayLock", narrow pure(guest) safe_array_lock),
    api!(Oleaut32, "SafeArrayPtrOfIndex", narrow pure(guest) safe_array_ptr_of_index),
    api!(Oleaut32, "SafeArrayPutElement", safe_array_put_element),
    api!(Oleaut32, "SafeArrayUnaccessData", narrow pure(guest) safe_array_unlock),
    api!(Oleaut32, "SafeArrayUnlock", narrow pure(guest) safe_array_unlock),
];

/// 配列 `array` の、番地 `indices` の添字の要素の番地 ([`Array::element_at`])。
///
/// # 契約
/// - 拒む: [`Array::element_at`] の拒むもの
/// - 後: 要素の番地 @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Array, u32) -> Result<Va, Stop>)]
fn element(ctx: &mut Ctx<'_, '_, Oleaut32>, array: Array, indices: u32) -> Result<Va, Stop> {
    let found = array.element_at(&mut guest(ctx), indices);
    lift(ctx, found)
}

/// 番地 `array` の配列の、番地 `indices` の添字の要素へ、値を置く手順を積む。
///
/// # 契約
/// - 拒む: NULL の配列と添字は E_INVALIDARG、錠の数が上限なら E_UNEXPECTED、他は [`Array::element_at`] の答え。レコードの配列は `Unsupported`、kome の失敗なら `End`
/// - 後: 数は番地 `value` から写す。`value` そのものが値の BSTR は写しを作り、オブジェクトは前の値を Release してから AddRef する。VARIANT は番地 `value` から写す。間だけ錠をかける @test(sake::guests sause::the_default_host_matches_windows) @test(sake::guests saown::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, u32, u32) -> Result<(), Stop>)]
fn store(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, array: u32, indices: u32, value: u32) -> Result<(), Stop> {
    let array = read(ctx, array, E_INVALIDARG)?;
    if indices == 0 {
        return Err(failed(E_INVALIDARG));
    }
    if array.locks >= MOST_LOCKS {
        return Err(failed(E_UNEXPECTED));
    }
    let place = element(ctx, array, indices)?;
    let Some(owned) = owned(ctx, array)? else {
        let bytes = bytes_at(ctx, Va::new(value), array.element)?;
        return put(ctx, place, &bytes);
    };
    let at = place.get();
    hold(ctx, work, array)?;
    match owned {
        Owned::Text => {
            let copy = text(ctx, work.api(), value)?;
            let old = word_at(ctx, at)?;
            work.next(&[Op::Word { at, word: copy }, Op::FreeText(old)]);
        }
        Owned::Object => {
            let old = word_at(ctx, at)?;
            work.next(&[Op::Release(old), Op::Word { at, word: value }, Op::Keep(value)]);
        }
        Owned::Variant => variant::assign(ctx, work, at, value)?,
    }
    Ok(())
}

/// 配列 `array` に錠をかけ、`work` の終わりに外す手順を積む。
///
/// # 契約
/// - 前: 錠の数は [`MOST_LOCKS`] より少ない @caller
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 錠の数を一つ増やした。処理が失敗しても外す @test(sake::guests saown::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, Array) -> Result<(), Stop>)]
fn hold(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, array: Array) -> Result<(), Stop> {
    written(ctx, |guest| array.set_locks(guest, array.locks.saturating_add(1)))?;
    work.next(&[Op::Unlock(array.at)]);
    Ok(())
}

/// 番地 `array` の配列の、番地 `indices` の添字の要素を、番地 `value` へ取る手順を積む。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、錠の数が上限なら一つ減らして E_UNEXPECTED、他は [`Array::element_at`] の答え。レコードの配列は `Unsupported`、kome の失敗なら `End`
/// - 後: 数は写し、BSTR は写しを作り (NULL は長さ 0 の BSTR)、オブジェクトは AddRef する。VARIANT は種類を 0 にしてから写す。`value` に前からあるものは放さない。間だけ錠をかける @test(sake::guests sause::the_default_host_matches_windows) @test(sake::guests saown::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, u32, u32) -> Result<(), Stop>)]
fn load(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, array: u32, indices: u32, value: u32) -> Result<(), Stop> {
    let array = read(ctx, array, E_INVALIDARG)?;
    if indices == 0 || value == 0 {
        return Err(failed(E_INVALIDARG));
    }
    if array.locks >= MOST_LOCKS {
        written(ctx, |guest| array.set_locks(guest, array.locks.saturating_sub(1)))?;
        return Err(failed(E_UNEXPECTED));
    }
    let place = element(ctx, array, indices)?;
    let Some(owned) = owned(ctx, array)? else {
        let bytes = bytes_at(ctx, place, array.element)?;
        return put(ctx, Va::new(value), &bytes);
    };
    let from = place.get();
    hold(ctx, work, array)?;
    match owned {
        Owned::Text => {
            let string = word_at(ctx, from)?;
            let copy = bstr::duplicate(ctx, work.api(), string)?;
            work.next(&[Op::Word { at: value, word: copy }]);
        }
        Owned::Object => {
            let object = word_at(ctx, from)?;
            work.next(&[Op::Word { at: value, word: object }, Op::Keep(object)]);
        }
        Owned::Variant => work.next(&[Op::Kind { at: value, kind: 0 }, Op::Place { to: value, from }]),
    }
    Ok(())
}

/// `SafeArrayGetElement(配列, 添字, 値)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`load`] @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn safe_array_get_element(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, indices, value): (Va, Va, Va)) -> Result<Reply, End> {
    let mut work = Errand::new(Called::SafeArrayGetElement);
    let first = load(ctx, &mut work, array.get(), indices.get(), value.get());
    start(ctx, work, first)
}

/// `SafeArrayPutElement(配列, 添字, 値)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`store`] @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn safe_array_put_element(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, indices, value): (Va, Va, Va)) -> Result<Reply, End> {
    let mut work = Errand::new(Called::SafeArrayPutElement);
    let first = store(ctx, &mut work, array.get(), indices.get(), value.get());
    start(ctx, work, first)
}

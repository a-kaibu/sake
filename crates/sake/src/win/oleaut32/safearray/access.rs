//! SAFEARRAY の範囲・錠・要素の関数。
//!
//! - どの NULL の引数も E_INVALIDARG (SafeArrayGetDim と SafeArrayGetElemsize は 0)。最後のエラーはどれも変えない。
//! - 錠の数は 0xFFFF まで。それ以上の錠と、0 の錠を外すのは E_UNEXPECTED。
//! - SafeArrayPutElement と SafeArrayGetElement は、間だけ錠をかける。かけられなければ E_UNEXPECTED で、SafeArrayGetElement はそのとき
//!   錠の数を一つ減らす。
//! - データの無い配列の要素は、添字を見ずに E_INVALIDARG。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::args::Number;
use crate::win::ctx::Ctx;
use crate::win::oleaut32::answer::word_at;
use crate::win::oleaut32::work::{Op, Errand, start};
use crate::win::oleaut32::{Oleaut32, bstr, variant};

use super::elements::text;
use super::layout::{Owned, place, vartype};
use super::{Array, BOUND, DISP_E_BADINDEX, DISP_E_OVERFLOW, E_INVALIDARG, E_UNEXPECTED, HEAD, S_OK, Stop, after, bounds_at, bytes_at, failed, indices_at, put, settled};

/// 範囲・錠・要素の関数。
pub static APIS: [Api; 12] = [
    api!(Oleaut32, "SafeArrayAccessData", typed safe_array_access_data),
    api!(Oleaut32, "SafeArrayGetDim", typed safe_array_get_dim),
    api!(Oleaut32, "SafeArrayGetElement", typed safe_array_get_element),
    api!(Oleaut32, "SafeArrayGetElemsize", typed safe_array_get_elemsize),
    api!(Oleaut32, "SafeArrayGetLBound", typed safe_array_get_lbound),
    api!(Oleaut32, "SafeArrayGetUBound", typed safe_array_get_ubound),
    api!(Oleaut32, "SafeArrayGetVartype", typed safe_array_get_vartype),
    api!(Oleaut32, "SafeArrayLock", typed safe_array_lock),
    api!(Oleaut32, "SafeArrayPtrOfIndex", typed safe_array_ptr_of_index),
    api!(Oleaut32, "SafeArrayPutElement", typed safe_array_put_element),
    api!(Oleaut32, "SafeArrayUnaccessData", typed safe_array_unlock),
    api!(Oleaut32, "SafeArrayUnlock", typed safe_array_unlock),
];

/// 錠の数の上限。
const MOST_LOCKS: u32 = 0xFFFF;
/// 32 ビットに収まらない上限の代わりに書く値。
const NO_UPPER: i32 = -1;

/// 番地 `array` の配列の、`dim` 番目 (左から 1) の次元の範囲の端を `out` へ書く。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、無い次元は DISP_E_BADINDEX の答え。kome の失敗なら `End`
/// - 後: `upper` でなければ下限、`upper` なら上限を書いて S_OK。上限が 32 ビットに収まらなければ DISP_E_OVERFLOW で、数が 0x7FFFFFFF までなら [`NO_UPPER`] を書く @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と次元はどの値でも (範囲を確かめる)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32, u32, u32, bool) -> Result<u32, Stop>)]
fn edge(ctx: &mut Ctx<'_, '_, Oleaut32>, array: u32, dim: u32, out: u32, upper: bool) -> Result<u32, Stop> {
    let array = Array::read(ctx, array, E_INVALIDARG)?;
    if out == 0 {
        return Err(failed(E_INVALIDARG));
    }
    let stored = u32::from(array.dims).checked_sub(dim).filter(|_| dim != 0).ok_or(failed(DISP_E_BADINDEX))?;
    let found = bounds_at(ctx, after(array.at, stored.saturating_mul(BOUND).saturating_add(HEAD)), 1)?;
    let &[bound] = found.as_slice() else { return Err(failed(DISP_E_BADINDEX)) };
    if !upper {
        put(ctx, Va::new(out), &bound.low.to_le_bytes())?;
        return Ok(S_OK);
    }
    if i32::try_from(bound.count).is_err() {
        return Err(failed(DISP_E_OVERFLOW));
    }
    let high = bound.upper();
    put(ctx, Va::new(out), &high.unwrap_or(NO_UPPER).to_le_bytes())?;
    Ok(if high.is_some() { S_OK } else { DISP_E_OVERFLOW })
}

/// 番地 `array` の配列の型を `out` へ書く。
///
/// # 契約
/// - 拒む: NULL と、型の分からない配列は E_INVALIDARG の答え。kome の失敗なら `End`
/// - 後: [`vartype`] を書いて S_OK @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32, u32) -> Result<u32, Stop>)]
fn type_of(ctx: &mut Ctx<'_, '_, Oleaut32>, array: u32, out: u32) -> Result<u32, Stop> {
    let array = Array::read(ctx, array, E_INVALIDARG)?;
    if out == 0 {
        return Err(failed(E_INVALIDARG));
    }
    let stored = ctx.read_or_raise::<u32>(Va::new(array.at.wrapping_sub(4)))?.map_err(Stop::Answer)?;
    let found = vartype(array.features, stored).ok_or(failed(E_INVALIDARG))?;
    put(ctx, Va::new(out), &found.to_le_bytes())?;
    Ok(S_OK)
}

/// 番地 `array` の配列に錠をかける。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、[`MOST_LOCKS`] 以上なら E_UNEXPECTED の答え。kome の失敗なら `End`
/// - 後: 錠の数を一つ増やした配列 @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<Array, Stop>)]
fn lock(ctx: &mut Ctx<'_, '_, Oleaut32>, array: u32) -> Result<Array, Stop> {
    let array = Array::read(ctx, array, E_INVALIDARG)?;
    if array.locks >= MOST_LOCKS {
        return Err(failed(E_UNEXPECTED));
    }
    array.set_locks(ctx, array.locks.saturating_add(1))?;
    Ok(array)
}

/// 番地 `array` の配列の錠を一つ外す。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、錠が無ければ E_UNEXPECTED の答え。kome の失敗なら `End`
/// - 後: 錠の数を一つ減らして S_OK @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<u32, Stop>)]
fn unlock(ctx: &mut Ctx<'_, '_, Oleaut32>, array: u32) -> Result<u32, Stop> {
    let array = Array::read(ctx, array, E_INVALIDARG)?;
    array.set_locks(ctx, array.locks.checked_sub(1).ok_or(failed(E_UNEXPECTED))?)?;
    Ok(S_OK)
}

/// 番地 `array` の配列に錠をかけて、データの番地を `out` へ書く。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、[`lock`] の拒むものはその答え (どれも `out` に触れない)。kome の失敗なら `End`
/// - 後: S_OK @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 錠をかけた後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32, u32) -> Result<u32, Stop>)]
fn access(ctx: &mut Ctx<'_, '_, Oleaut32>, array: u32, out: u32) -> Result<u32, Stop> {
    if out == 0 {
        return Err(failed(E_INVALIDARG));
    }
    let array = lock(ctx, array)?;
    put(ctx, Va::new(out), &array.data.to_le_bytes())?;
    Ok(S_OK)
}

/// 配列 `array` の、番地 `indices` の添字の要素の番地。
///
/// # 契約
/// - 拒む: データが無ければ E_INVALIDARG、範囲の外なら DISP_E_BADINDEX の答え。kome の失敗なら `End`
/// - 後: データの始めから [`place`] の位置 @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Array, u32) -> Result<Va, Stop>)]
fn element_at(ctx: &mut Ctx<'_, '_, Oleaut32>, array: Array, indices: u32) -> Result<Va, Stop> {
    if array.data == 0 {
        return Err(failed(E_INVALIDARG));
    }
    let bounds = bounds_at(ctx, array.bounds(), array.dims)?;
    let indices = indices_at(ctx, Va::new(indices), array.dims)?;
    place(array.element, &bounds, &indices).map(|offset| after(array.data, offset)).ok_or(failed(DISP_E_BADINDEX))
}

/// 番地 `array` の配列の、番地 `indices` の添字の要素の番地を `out` へ書く。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、他は [`element_at`] の答え (どれも `out` に触れない)。kome の失敗なら `End`
/// - 後: S_OK @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32, u32, u32) -> Result<u32, Stop>)]
fn point(ctx: &mut Ctx<'_, '_, Oleaut32>, array: u32, indices: u32, out: u32) -> Result<u32, Stop> {
    let array = Array::read(ctx, array, E_INVALIDARG)?;
    if indices == 0 || out == 0 {
        return Err(failed(E_INVALIDARG));
    }
    let place = element_at(ctx, array, indices)?;
    put(ctx, Va::new(out), &place.get().to_le_bytes())?;
    Ok(S_OK)
}

/// 番地 `array` の配列の、番地 `indices` の添字の要素へ、値を置く手順を積む。
///
/// # 契約
/// - 拒む: NULL の配列と添字は E_INVALIDARG、錠の数が上限なら E_UNEXPECTED、他は [`element_at`] の答え。レコードの配列は `Unsupported`、kome の失敗なら `End`
/// - 後: 数は番地 `value` から写す。`value` そのものが値の BSTR は写しを作り、オブジェクトは前の値を Release してから AddRef する。VARIANT は番地 `value` から写す。間だけ錠をかける @test(sake::guests sause::the_default_host_matches_windows) @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, u32, u32) -> Result<(), Stop>)]
fn store(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, array: u32, indices: u32, value: u32) -> Result<(), Stop> {
    let array = Array::read(ctx, array, E_INVALIDARG)?;
    if indices == 0 {
        return Err(failed(E_INVALIDARG));
    }
    if array.locks >= MOST_LOCKS {
        return Err(failed(E_UNEXPECTED));
    }
    let place = element_at(ctx, array, indices)?;
    let Some(owned) = array.owned(work.api())? else {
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
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, Array) -> Result<(), Stop>)]
fn hold(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, array: Array) -> Result<(), Stop> {
    array.set_locks(ctx, array.locks.saturating_add(1))?;
    work.next(&[Op::Unlock(array.at)]);
    Ok(())
}

/// 番地 `array` の配列の、番地 `indices` の添字の要素を、番地 `value` へ取る手順を積む。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、錠の数が上限なら一つ減らして E_UNEXPECTED、他は [`element_at`] の答え。レコードの配列は `Unsupported`、kome の失敗なら `End`
/// - 後: 数は写し、BSTR は写しを作り (NULL は長さ 0 の BSTR)、オブジェクトは AddRef する。VARIANT は種類を 0 にしてから写す。`value` に前からあるものは放さない。間だけ錠をかける @test(sake::guests sause::the_default_host_matches_windows) @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, u32, u32) -> Result<(), Stop>)]
fn load(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, array: u32, indices: u32, value: u32) -> Result<(), Stop> {
    let array = Array::read(ctx, array, E_INVALIDARG)?;
    if indices == 0 || value == 0 {
        return Err(failed(E_INVALIDARG));
    }
    if array.locks >= MOST_LOCKS {
        array.set_locks(ctx, array.locks.saturating_sub(1))?;
        return Err(failed(E_UNEXPECTED));
    }
    let place = element_at(ctx, array, indices)?;
    let Some(owned) = array.owned(work.api())? else {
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

/// `SafeArrayAccessData(配列, 出力)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`access`] @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va)) -> Result<Reply, End>)]
fn safe_array_access_data(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, out): (Va, Va)) -> Result<Reply, End> {
    settled(access(ctx, array.get(), out.get()))
}

/// `SafeArrayGetDim(配列)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 次元の数。NULL は 0 @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va,)) -> Result<Reply, End>)]
fn safe_array_get_dim(ctx: &mut Ctx<'_, '_, Oleaut32>, (array,): (Va,)) -> Result<Reply, End> {
    settled(Array::read(ctx, array.get(), 0).map(|array| u32::from(array.dims)))
}

/// `SafeArrayGetElement(配列, 添字, 値)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`load`] @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn safe_array_get_element(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, indices, value): (Va, Va, Va)) -> Result<Reply, End> {
    let mut work = Errand::new("SafeArrayGetElement");
    let first = load(ctx, &mut work, array.get(), indices.get(), value.get());
    start(ctx, work, first)
}

/// `SafeArrayGetElemsize(配列)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 要素の大きさ。NULL は 0 @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va,)) -> Result<Reply, End>)]
fn safe_array_get_elemsize(ctx: &mut Ctx<'_, '_, Oleaut32>, (array,): (Va,)) -> Result<Reply, End> {
    settled(Array::read(ctx, array.get(), 0).map(|array| array.element))
}

/// `SafeArrayGetLBound(配列, 次元, 出力)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 下限の [`edge`] @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Number, Va)) -> Result<Reply, End>)]
fn safe_array_get_lbound(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, dim, out): (Va, Number, Va)) -> Result<Reply, End> {
    settled(edge(ctx, array.get(), dim.0, out.get(), false))
}

/// `SafeArrayGetUBound(配列, 次元, 出力)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 上限の [`edge`] @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Number, Va)) -> Result<Reply, End>)]
fn safe_array_get_ubound(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, dim, out): (Va, Number, Va)) -> Result<Reply, End> {
    settled(edge(ctx, array.get(), dim.0, out.get(), true))
}

/// `SafeArrayGetVartype(配列, 出力)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`type_of`] @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va)) -> Result<Reply, End>)]
fn safe_array_get_vartype(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, out): (Va, Va)) -> Result<Reply, End> {
    settled(type_of(ctx, array.get(), out.get()))
}

/// `SafeArrayLock(配列)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`lock`] して S_OK @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va,)) -> Result<Reply, End>)]
fn safe_array_lock(ctx: &mut Ctx<'_, '_, Oleaut32>, (array,): (Va,)) -> Result<Reply, End> {
    settled(lock(ctx, array.get()).map(|_| S_OK))
}

/// `SafeArrayPtrOfIndex(配列, 添字, 出力)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`point`] @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn safe_array_ptr_of_index(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, indices, out): (Va, Va, Va)) -> Result<Reply, End> {
    settled(point(ctx, array.get(), indices.get(), out.get()))
}

/// `SafeArrayPutElement(配列, 添字, 値)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`store`] @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn safe_array_put_element(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, indices, value): (Va, Va, Va)) -> Result<Reply, End> {
    let mut work = Errand::new("SafeArrayPutElement");
    let first = store(ctx, &mut work, array.get(), indices.get(), value.get());
    start(ctx, work, first)
}

/// `SafeArrayUnlock(配列)` と `SafeArrayUnaccessData(配列)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`unlock`] @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va,)) -> Result<Reply, End>)]
fn safe_array_unlock(ctx: &mut Ctx<'_, '_, Oleaut32>, (array,): (Va,)) -> Result<Reply, End> {
    settled(unlock(ctx, array.get()))
}

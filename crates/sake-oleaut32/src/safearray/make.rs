//! SAFEARRAY を作る関数。
//!
//! - SafeArrayCreate と SafeArrayCreateEx は、記述を作ってからデータを取る。データが取れなければ記述を放して NULL (最後のエラーは 0)。
//!   要素にならない型・NULL の範囲・0 個か 0xFFFF を超える次元は、何も確保せず NULL。
//! - SafeArrayCreateVector の、記述とデータの大きさの和は 0x7FFFFFFF まで。超えれば何も確保せず NULL。
//! - SafeArrayAllocDescriptorEx はどの型も断らず、型か IID を置く。要素の大きさは 0 のまま。
//! - SafeArrayAllocData は錠も前のデータも見ず、新しいデータに替える。

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, Number, Offset, ValueType};
use crate::cases::Oleaut32Case;
use sake::win::ctx::Ctx;
use crate::Oleaut32;

use sake_oleaut32_core::layout::{self, Bound, CREATE_VECTOR, VT_DISPATCH, VT_RECORD, size};
use super::{Array, BOUND, E_INVALIDARG, E_OUTOFMEMORY, E_POINTER, HEAD, HIDDEN, S_OK, Stop, after, block, bounds_at, failed, free, put, settled};

/// 配列を作る関数。
pub static APIS: [Api; 6] = [
    api!(Oleaut32, "SafeArrayAllocData", safe_array_alloc_data),
    api!(Oleaut32, "SafeArrayAllocDescriptor", safe_array_alloc_descriptor),
    api!(Oleaut32, "SafeArrayAllocDescriptorEx", safe_array_alloc_descriptor_ex),
    api!(Oleaut32, "SafeArrayCreate", safe_array_create),
    api!(Oleaut32, "SafeArrayCreateEx", safe_array_create_ex),
    api!(Oleaut32, "SafeArrayCreateVector", safe_array_create_vector),
];

/// IID の、IDispatch と IUnknown で違う最初の語と、残り。
const IID_DISPATCH: u32 = 0x0002_0400;
const IID_REST: [u8; 12] = [0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
/// 記述とデータを合わせた大きさの上限 (SafeArrayCreateVector)。
const VECTOR_MOST: u32 = 0x7FFF_FFFF;

/// 型の引数 `vartype` の、使われる下位の 16 ビット。
const fn kind(vartype: u32) -> u16 {
    let [low, high, ..] = vartype.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 記述に書く欄。
#[derive(Debug, Clone, Copy)]
struct Plan {
    dims: u16,
    /// 型 (SafeArrayAllocDescriptor は `None`)。
    vartype: Option<u16>,
    /// 要素の大きさ。
    element: u32,
    /// 前に置くものの旗の他の旗。
    features: u16,
    /// 記述の後ろに続けるデータの大きさ。
    room: u32,
}

/// `plan` の記述。
///
/// # 契約
/// - 拒む: 取れなければ `None` で最後のエラーは ERROR_NOT_ENOUGH_MEMORY。kome の失敗なら `End`
/// - 後: 範囲が全て 0 でデータの無い記述の番地。前には型か IID を置く @test(sake::guests samake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Plan) -> Result<Option<u32>, Stop>)]
fn descriptor(ctx: &mut Ctx<'_, '_, Oleaut32>, plan: Plan) -> Result<Option<u32>, Stop> {
    let bounds = u32::from(plan.dims).saturating_mul(BOUND);
    let Some(start) = block(ctx, plan.room.saturating_add(bounds).saturating_add(HIDDEN).saturating_add(HEAD))? else {
        return Ok(None);
    };
    let kept = plan.vartype.map(layout::hidden).absent(Absent::Omitted, 0);
    if kept == layout::HAVE_IID {
        let first = if plan.vartype == Some(VT_DISPATCH) { IID_DISPATCH } else { 0 };
        put(ctx, Va::new(start), &first.to_le_bytes())?;
        put(ctx, after(start, 4), &IID_REST)?;
    } else if let Some(vartype) = plan.vartype.filter(|_| kept == layout::HAVE_VARTYPE) {
        put(ctx, after(start, HIDDEN - 4), &u32::from(vartype).to_le_bytes())?;
    }
    let ([a, b], [c, d]) = (plan.dims.to_le_bytes(), (plan.features | kept).to_le_bytes());
    put(ctx, after(start, HIDDEN), &[a, b, c, d])?;
    put(ctx, after(start, HIDDEN + 4), &plan.element.to_le_bytes())?;
    Ok(Some(after(start, HIDDEN).get()))
}

/// 次元の数 `dims` の、型 `vartype` の空の記述を `out` へ書く (SafeArrayAllocDescriptor と SafeArrayAllocDescriptorEx)。
///
/// # 契約
/// - 拒む: 0 個か 0xFFFF を超える次元は E_INVALIDARG、NULL の `out` は E_POINTER、取れなければ E_OUTOFMEMORY の答え。kome の失敗なら `End`
/// - 後: S_OK @test(sake::guests samake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を書く途中で止まる
///
/// 篩型で絞らない: 数と番地はどの値でも (範囲を確かめる)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Option<u16>, u32, u32) -> Result<u32, Stop>)]
fn describe(ctx: &mut Ctx<'_, '_, Oleaut32>, vartype: Option<u16>, dims: u32, out: u32) -> Result<u32, Stop> {
    let dims = u16::try_from(dims).ok().filter(|dims| *dims != 0).ok_or(failed(E_INVALIDARG))?;
    if out == 0 {
        return Err(failed(E_POINTER));
    }
    let made = descriptor(ctx, Plan { dims, vartype, element: 0, features: 0, room: 0 })?.ok_or(failed(E_OUTOFMEMORY))?;
    put(ctx, Va::new(out), &made.to_le_bytes())?;
    Ok(S_OK)
}

/// 型 `vartype` と、番地 `bounds` の `dims` 個の範囲 (左の次元から) の配列。`iid` は要素の IID の番地 (0 なら決まった IID)。
///
/// # 契約
/// - 拒む: 作れなければ NULL の答え。kome の失敗なら `End`
/// - 後: 全ての要素が 0 の配列の番地 @test(sake::guests samake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を書く途中で止まる
///
/// 篩型で絞らない: 数と番地はどの値でも (範囲を確かめる)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u16, u32, u32, u32) -> Result<u32, Stop>)]
fn create(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, vartype: u16, dims: u32, bounds: u32, iid: u32) -> Result<u32, Stop> {
    layout::element(vartype).ok_or(failed(0))?;
    let dims = u16::try_from(dims).ok().filter(|dims| *dims != 0 && bounds != 0).ok_or(failed(0))?;
    let mut bounds = bounds_at(ctx, Va::new(bounds), dims)?;
    bounds.reverse();
    let made = apart(ctx, api, vartype, &bounds)?;
    if made != 0 && iid != 0 && layout::hidden(vartype) == layout::HAVE_IID {
        let iid = super::bytes_at(ctx, Va::new(iid), HIDDEN)?;
        put(ctx, Va::new(made.wrapping_sub(HIDDEN)), &iid)?;
    }
    Ok(made)
}

/// 型 `vartype` で範囲 `bounds` (右の次元から) の、データを記述と別に取る配列。
///
/// # 契約
/// - 拒む: 要素にならない型か、記述を取れなければ NULL の答え。kome の失敗なら `End`
/// - 後: 全ての要素が 0 の配列の番地。データを取れなければ記述を放して 0 @test(sake::guests samake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u16, &[Bound]) -> Result<u32, Stop>)]
pub(super) fn apart(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, vartype: u16, bounds: &[Bound]) -> Result<u32, Stop> {
    let (element, features) = layout::element(vartype).ok_or(failed(0))?;
    let dims = u16::try_from(bounds.len()).map_err(|_| failed(0))?;
    let made = descriptor(ctx, Plan { dims, vartype: Some(vartype), element, features, room: 0 })?.ok_or(failed(0))?;
    let bytes: Vec<u8> = bounds.iter().flat_map(|bound| bound.to_bytes()).collect();
    let array = Array::read(ctx, made, 0)?;
    put(ctx, array.bounds(), &bytes)?;
    if fill(ctx, array, bounds)? {
        return Ok(made);
    }
    free(ctx, api, made.wrapping_sub(HIDDEN))?;
    Ok(0)
}

/// 範囲 `bounds` の配列 `array` に、0 で埋めた新しいデータを持たせる。
///
/// # 契約
/// - 拒む: 大きさが 32 ビットを超えるか取れなければ偽 (取れないときだけ最後のエラーは ERROR_NOT_ENOUGH_MEMORY)。kome の失敗なら `End`
/// - 後: 新しいデータの番地を書いて真 @test(sake::guests samake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Array, &[Bound]) -> Result<bool, Stop>)]
fn fill(ctx: &mut Ctx<'_, '_, Oleaut32>, array: Array, bounds: &[Bound]) -> Result<bool, Stop> {
    let Some(bytes) = size(array.element, bounds) else { return Ok(false) };
    let Some(data) = block(ctx, bytes)? else { return Ok(false) };
    array.set_data(ctx, data)?;
    Ok(true)
}

/// 型 `vartype` の、下限 `low` で `count` 個の一次元の配列。
///
/// # 契約
/// - 拒む: 作れなければ NULL の答え。kome の失敗なら `End`
/// - 後: 全ての要素が 0 の、データが記述に続く配列の番地 @test(sake::guests samake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を書く途中で止まる
///
/// 篩型で絞らない: 数はどの値でも (範囲を確かめる)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u16, Bound) -> Result<u32, Stop>)]
fn vector(ctx: &mut Ctx<'_, '_, Oleaut32>, vartype: u16, bound: Bound) -> Result<u32, Stop> {
    let (element, features) = layout::element(vartype).ok_or(failed(0))?;
    let room = size(element, &[bound]).filter(|room| *room <= VECTOR_MOST - HEAD - BOUND).ok_or(failed(0))?;
    let made = descriptor(ctx, Plan { dims: 1, vartype: Some(vartype), element, features: features | CREATE_VECTOR, room })?.ok_or(failed(0))?;
    let array = Array::read(ctx, made, 0)?;
    put(ctx, array.bounds(), &bound.to_bytes())?;
    array.set_data(ctx, after(made, HEAD + BOUND).get())?;
    Ok(made)
}

/// 番地 `array` の配列に新しいデータを持たせる。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、大きすぎれば E_OUTOFMEMORY の答え。kome の失敗なら `End`
/// - 後: S_OK @test(sake::guests samake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<u32, Stop>)]
fn allocate(ctx: &mut Ctx<'_, '_, Oleaut32>, array: u32) -> Result<u32, Stop> {
    let array = Array::read(ctx, array, E_INVALIDARG)?;
    let bounds = bounds_at(ctx, array.bounds(), array.dims)?;
    Ok(if fill(ctx, array, &bounds)? { S_OK } else { E_OUTOFMEMORY })
}

/// `SafeArrayAllocData(配列)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`allocate`] @test(sake::guests samake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va,)) -> Result<Reply, End>)]
fn safe_array_alloc_data(ctx: &mut Ctx<'_, '_, Oleaut32>, (array,): (Va,)) -> Result<Reply, End> {
    settled(allocate(ctx, array.get()))
}

/// `SafeArrayAllocDescriptor(次元の数, 出力)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 型の無い [`describe`] @test(sake::guests samake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Number, Va)) -> Result<Reply, End>)]
fn safe_array_alloc_descriptor(ctx: &mut Ctx<'_, '_, Oleaut32>, (dims, out): (Number, Va)) -> Result<Reply, End> {
    settled(describe(ctx, None, dims.0, out.get()))
}

/// `SafeArrayAllocDescriptorEx(型, 次元の数, 出力)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`describe`] @test(sake::guests samake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (ValueType, Number, Va)) -> Result<Reply, End>)]
fn safe_array_alloc_descriptor_ex(ctx: &mut Ctx<'_, '_, Oleaut32>, (vartype, dims, out): (ValueType, Number, Va)) -> Result<Reply, End> {
    settled(describe(ctx, Some(kind(vartype.0)), dims.0, out.get()))
}

/// `SafeArrayCreate(型, 次元の数, 範囲)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 決まった IID の [`create`] @test(sake::guests samake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (ValueType, Number, Va)) -> Result<Reply, End>)]
fn safe_array_create(ctx: &mut Ctx<'_, '_, Oleaut32>, (vartype, dims, bounds): (ValueType, Number, Va)) -> Result<Reply, End> {
    settled(create(ctx, "SafeArrayCreate", kind(vartype.0), dims.0, bounds.get(), 0))
}

/// `SafeArrayCreateEx(型, 次元の数, 範囲, IID か IRecordInfo)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`create`] @test(sake::guests samake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (ValueType, Number, Va, Va)) -> Result<Reply, End>)]
fn safe_array_create_ex(ctx: &mut Ctx<'_, '_, Oleaut32>, (vartype, dims, bounds, extra): (ValueType, Number, Va, Va)) -> Result<Reply, End> {
    if kind(vartype.0) == VT_RECORD && extra.get() != 0 {
        return Err(unsupported("SafeArrayCreateEx", Oleaut32Case::RecordArray));
    }
    settled(create(ctx, "SafeArrayCreateEx", kind(vartype.0), dims.0, bounds.get(), extra.get()))
}

/// `SafeArrayCreateVector(型, 下限, 数)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`vector`] @test(sake::guests samake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (ValueType, Offset, DataLength)) -> Result<Reply, End>)]
fn safe_array_create_vector(ctx: &mut Ctx<'_, '_, Oleaut32>, (vartype, low, count): (ValueType, Offset, DataLength)) -> Result<Reply, End> {
    settled(vector(ctx, kind(vartype.0), Bound { count: count.0, low: low.0.cast_signed() }))
}

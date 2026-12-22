//! SAFEARRAY を写す関数。
//!
//! - SafeArrayCopy は、記述の前の 16 バイト・次元・要素の大きさ・範囲を写した新しい配列を作る。旗は型と要素の旗だけが残り、錠は 0。写せない
//!   要素が在れば、作りかけの配列を放して NULL を書く。
//! - SafeArrayCopyData は、次元の数と各次元の数だけを確かめ、型も下限も見ない。前の要素の持つものは、一つずつ入れ替えながら放す。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Oleaut32Case;
use crate::win::ctx::Ctx;
use crate::win::oleaut32::Oleaut32;
use crate::win::oleaut32::work::{Op, Work, start};

use super::elements::{Elements, Job};
use super::layout::{Owned, copied, size};
use super::{Array, BOUND, E_INVALIDARG, E_OUTOFMEMORY, HEAD, HIDDEN, Stop, after, block, bounds_at, bytes_at, failed, free, put, release};

/// 写す関数。
pub static APIS: [Api; 2] = [
    api!(Oleaut32, "SafeArrayCopy", safe_array_copy),
    api!(Oleaut32, "SafeArrayCopyData", safe_array_copy_data),
];

/// 番地 `array` の配列の写しを作り、その番地を `out` へ書く手順を積む。
///
/// # 契約
/// - 拒む: 取れなければ `out` へ NULL を書いて E_OUTOFMEMORY の答え。レコードの配列は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL の配列は NULL を書く。他の規則はこのファイルの先頭 @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 新しい記述を書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Work, u32, u32) -> Result<(), Stop>)]
pub(in crate::win::oleaut32) fn duplicate(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Work, array: u32, out: u32) -> Result<(), Stop> {
    put(ctx, Va::new(out), &[0; 4])?;
    if array == 0 {
        return Ok(());
    }
    let from = Array::read(ctx, array, E_INVALIDARG)?;
    let owned = from.owned(work.api())?;
    let bounds = bounds_at(ctx, from.bounds(), from.dims)?;
    let bytes = size(from.element, &bounds).ok_or(failed(E_OUTOFMEMORY))?;
    let room = u32::from(from.dims).saturating_mul(BOUND).saturating_add(HEAD).saturating_add(HIDDEN);
    let start = block(ctx, room)?.ok_or(failed(E_OUTOFMEMORY))?;
    let Some(data) = block(ctx, bytes)? else {
        free(ctx, work.api(), start)?;
        return Err(failed(E_OUTOFMEMORY));
    };
    let whole = bytes_at(ctx, Va::new(from.at.wrapping_sub(HIDDEN)), room)?;
    put(ctx, Va::new(start), &whole)?;
    let to = Array { at: after(start, HIDDEN).get(), features: copied(from.features), locks: 0, data, ..from };
    to.set_features(ctx, to.features)?;
    to.set_locks(ctx, to.locks)?;
    to.set_data(ctx, to.data)?;
    work.next(&[Op::Made { array: to.at, out }]);
    fill(ctx, work, from, to, owned, bytes)
}

/// 配列 `from` の `bytes` バイトのデータを、配列 `to` へ写す手順を積む。`owned` は要素の持つ、放すもの。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 数は全てを一度に、他は要素を番地の順に入れ替える @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 書く途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Work, Array, Array, Option<Owned>, u32) -> Result<(), Stop>)]
fn fill(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Work, from: Array, to: Array, owned: Option<Owned>, bytes: u32) -> Result<(), Stop> {
    if bytes == 0 {
        return Ok(());
    }
    if let Some(owned) = owned {
        work.next(&[Op::Elements(Elements::new(owned, to, 0, bytes, Job::Replace { from: from.data }))]);
        return Ok(());
    }
    let contents = bytes_at(ctx, Va::new(from.data), bytes)?;
    put(ctx, Va::new(to.data), &contents)
}

/// 写しの途中で失敗した配列 `array` を放し、`out` へ NULL を書く手順を積む。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 写し終えた要素の持つものも放す @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Work, u32, u32) -> Result<(), Stop>)]
pub(in crate::win::oleaut32) fn discard(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Work, array: u32, out: u32) -> Result<(), Stop> {
    put(ctx, Va::new(out), &[0; 4])?;
    release::destroy(ctx, work, array, true)
}

/// 番地 `from` の配列のデータを、番地 `to` の配列へ写す手順を積む。
///
/// # 契約
/// - 拒む: NULL と、次元の数か各次元の数の違う配列は E_INVALIDARG の答え。レコードの配列と、持つものか大きさの違う要素は `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Work, u32, u32) -> Result<(), Stop>)]
fn copy_data(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Work, from: u32, to: u32) -> Result<(), Stop> {
    let from = Array::read(ctx, from, E_INVALIDARG)?;
    let to = Array::read(ctx, to, E_INVALIDARG)?;
    let (old, new) = (bounds_at(ctx, to.bounds(), to.dims)?, bounds_at(ctx, from.bounds(), from.dims)?);
    if old.len() != new.len() || old.iter().zip(&new).any(|(old, new)| old.count != new.count) {
        return Err(failed(E_INVALIDARG));
    }
    let owned = from.owned(work.api())?;
    if owned != to.owned(work.api())? || (owned.is_some() && from.element != to.element) {
        return Err(unsupported(work.api(), Oleaut32Case::ElementsMismatch).into());
    }
    let bytes = size(from.element, &new).ok_or(failed(E_INVALIDARG))?;
    fill(ctx, work, from, to, owned, bytes)
}

/// `SafeArrayCopy(配列, 出力)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 出力が NULL なら E_INVALIDARG、他は [`duplicate`] @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手順の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32)) -> Result<Reply, End>)]
fn safe_array_copy(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, out): (u32, u32)) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let mut work = Work::new("SafeArrayCopy");
    let first = duplicate(ctx, &mut work, array, out);
    start(ctx, work, first)
}

/// `SafeArrayCopyData(元, 行き先)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`copy_data`] @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手順の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32)) -> Result<Reply, End>)]
fn safe_array_copy_data(ctx: &mut Ctx<'_, '_, Oleaut32>, (from, to): (u32, u32)) -> Result<Reply, End> {
    let mut work = Work::new("SafeArrayCopyData");
    let first = copy_data(ctx, &mut work, from, to);
    start(ctx, work, first)
}

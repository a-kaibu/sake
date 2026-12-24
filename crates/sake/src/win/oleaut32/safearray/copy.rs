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
use crate::win::oleaut32::work::{Op, Errand, start};

use super::elements::{Elements, Job};
use super::layout::{Owned, copied, size};
use super::{Array, BOUND, E_INVALIDARG, E_OUTOFMEMORY, HEAD, HIDDEN, Stop, after, block, bounds_at, bytes_at, failed, free, put, release};

/// 写す関数。
pub static APIS: [Api; 2] = [
    api!(Oleaut32, "SafeArrayCopy", typed safe_array_copy),
    api!(Oleaut32, "SafeArrayCopyData", typed safe_array_copy_data),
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
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, u32) -> Result<(), Stop>)]
pub(in crate::win::oleaut32) fn duplicate(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, array: u32, out: u32) -> Result<(), Stop> {
    put(ctx, Va::new(out), &[0; 4])?;
    if array == 0 {
        return Ok(());
    }
    let twin = twin(ctx, work.api(), array)?;
    work.next(&[Op::Made { array: twin.to.at, out }]);
    fill(ctx, work, twin)
}

/// 持つもののない要素の配列 `array` の写し。
///
/// # 契約
/// - 拒む: 取れなければ E_OUTOFMEMORY の答え。NULL (Windows が落ちる) と、文字列やオブジェクトを持つ配列は `Unsupported`、kome の失敗なら `End`
/// - 後: 範囲と全ての要素が同じ、新しい配列の番地 @test(sake::guests varflag::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい記述を書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<u32, Stop>)]
pub(in crate::win::oleaut32) fn plain(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, array: u32) -> Result<u32, Stop> {
    if array == 0 || Array::read(ctx, array, E_INVALIDARG)?.owned(api)?.is_some() {
        return Err(unsupported(api, Oleaut32Case::ByteArrayShape).into());
    }
    let twin = twin(ctx, api, array)?;
    whole(ctx, twin)?;
    Ok(twin.to.at)
}

/// 要素をまだ写していない、配列とその写し。
#[derive(Debug, Clone, Copy)]
struct Twin {
    /// 元の配列。
    from: Array,
    /// 写し。
    to: Array,
    /// 要素の持つ、放すもの。
    owned: Option<Owned>,
    /// データのバイト数。
    bytes: u32,
}

/// 番地 `array` の配列と同じ形で、データが 0 の配列。
///
/// # 契約
/// - 拒む: 取れなければ E_OUTOFMEMORY の答え。レコードの配列は `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい記述を書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<Twin, Stop>)]
fn twin(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, array: u32) -> Result<Twin, Stop> {
    let from = Array::read(ctx, array, E_INVALIDARG)?;
    let owned = from.owned(api)?;
    let bounds = bounds_at(ctx, from.bounds(), from.dims)?;
    let bytes = size(from.element, &bounds).ok_or(failed(E_OUTOFMEMORY))?;
    let room = u32::from(from.dims).saturating_mul(BOUND).saturating_add(HEAD).saturating_add(HIDDEN);
    let start = block(ctx, room)?.ok_or(failed(E_OUTOFMEMORY))?;
    let Some(data) = block(ctx, bytes)? else {
        free(ctx, api, start)?;
        return Err(failed(E_OUTOFMEMORY));
    };
    let whole = bytes_at(ctx, Va::new(from.at.wrapping_sub(HIDDEN)), room)?;
    put(ctx, Va::new(start), &whole)?;
    let to = Array { at: after(start, HIDDEN).get(), features: copied(from.features), locks: 0, data, ..from };
    to.set_features(ctx, to.features)?;
    to.set_locks(ctx, to.locks)?;
    to.set_data(ctx, to.data)?;
    Ok(Twin { from, to, owned, bytes })
}

/// 全てのデータを一度に写す。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 写しのデータは元と同じ @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Twin) -> Result<(), Stop>)]
fn whole(ctx: &mut Ctx<'_, '_, Oleaut32>, twin: Twin) -> Result<(), Stop> {
    if twin.bytes == 0 {
        return Ok(());
    }
    let contents = bytes_at(ctx, Va::new(twin.from.data), twin.bytes)?;
    put(ctx, Va::new(twin.to.data), &contents)
}

/// 配列の全てのデータを、写しへ写す手順を積む。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 数は全てを一度に、他は要素を番地の順に入れ替える @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, Twin) -> Result<(), Stop>)]
fn fill(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, twin: Twin) -> Result<(), Stop> {
    let Some(owned) = twin.owned.filter(|_| twin.bytes != 0) else { return whole(ctx, twin) };
    work.next(&[Op::Elements(Elements::new(owned, twin.to, 0, twin.bytes, Job::Replace { from: twin.from.data }))]);
    Ok(())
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
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, u32) -> Result<(), Stop>)]
pub(in crate::win::oleaut32) fn discard(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, array: u32, out: u32) -> Result<(), Stop> {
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
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, u32) -> Result<(), Stop>)]
fn copy_data(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, from: u32, to: u32) -> Result<(), Stop> {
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
    fill(ctx, work, Twin { from, to, owned, bytes })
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
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va)) -> Result<Reply, End>)]
fn safe_array_copy(ctx: &mut Ctx<'_, '_, Oleaut32>, (array, out): (Va, Va)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let mut work = Errand::new("SafeArrayCopy");
    let first = duplicate(ctx, &mut work, array.get(), out.get());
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
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va)) -> Result<Reply, End>)]
fn safe_array_copy_data(ctx: &mut Ctx<'_, '_, Oleaut32>, (from, to): (Va, Va)) -> Result<Reply, End> {
    let mut work = Errand::new("SafeArrayCopyData");
    let first = copy_data(ctx, &mut work, from.get(), to.get());
    start(ctx, work, first)
}

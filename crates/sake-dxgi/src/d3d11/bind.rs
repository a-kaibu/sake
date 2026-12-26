//! 文脈に結び付けた物: 描く先・シェーダの資源・状態・シェーダ・頂点の並び。
//!
//! 実機 (guest/d3d11use.golden): 結び付けは見せる参照の数を変えず (内の参照で生かす)、Get は見せる参照を一つ増やす。
//! 同じ番を描く先とシェーダの資源の両方には結び付けない: 描く先にするとシェーダの口から外し、描く先を見る見え方は口に入らない。

use sake_d3d11_core::address::{self, Slots, Table};
use sake::win::args::{ComObject, DataLength, Index};
use super::Kind as Child;
use sake_d3d11_core::dxbc::Stage;
use sake_d3d11_core::pipeline::{Change, Exchange, Fit, Pipeline, Placed, RESOURCES, Seen, Slot, TARGETS, Targets, Unseen, VIEWS, fit};
use sake_d3d11_core::view::Role;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::object::{Kind, face, let_go, put};
use sake_d3d11_core::faces::Face;
use sake_d3d11_core::lives::Id;
use sake::win::state;

/// 今の描く先か見え方を残す数 (D3D11_KEEP_RENDER_TARGETS_AND_DEPTH_STENCIL・D3D11_KEEP_UNORDERED_ACCESS_VIEWS)。
const KEEP: u32 = u32::MAX;
impl Dxgi {
    /// 番号 `id` の文脈の状態。
    pub(super) fn pipeline(&self, id: Id) -> Result<&Pipeline<Id>, End> {
        match &self.object(id)?.kind {
            Kind::Child(Child::Context(pipeline)) => Ok(pipeline),
            Kind::Child(Child::Deferred(deferred)) => Ok(&deferred.pipeline),
            Kind::Child(_) | Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Device(_) => Err(state("文脈でないオブジェクト")),
        }
    }

    /// [`Dxgi::pipeline`] の書き換えられる形。
    pub(super) fn pipeline_mut(&mut self, id: Id) -> Result<&mut Pipeline<Id>, End> {
        if self.detached(id)? {
            self.discarded = Some(id);
        }
        match &mut self.object_mut(id)?.kind {
            Kind::Child(Child::Context(pipeline)) => Ok(pipeline),
            Kind::Child(Child::Deferred(deferred)) => Ok(&mut deferred.pipeline),
            Kind::Child(_) | Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Device(_) => Err(state("文脈でないオブジェクト")),
        }
    }
}

/// 呼び出しの間に状態を書いた、D3D10 の装置の ID3D11DeviceContext の状態を捨てる。
///
/// # 契約
/// - 拒む: 文脈が無いか、手放せなければ `End`
/// - 後: その文脈の状態は初めのもの @test(sake::guests d3d10ghost::the_default_host_matches_windows) @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手放す途中で止まる
pub(crate) fn discard_state(ctx: &mut Ctx<'_, '_, Dxgi>) -> Result<(), End> {
    let Some(context) = ctx.dll_mut().discarded.take() else {
        return Ok(());
    };
    let held = ctx.dll_mut().pipeline_mut(context)?.clear();
    ctx.dll_mut().discarded = None;
    held.into_iter().try_for_each(|id| let_go(ctx, id))
}

/// 資源 `resource` を見る見え方を、装置の直ちの文脈の全ての口から外す。
///
/// # 契約
/// - 拒む: 資源の装置か文脈が無いか、見え方を消せなければ `End`
/// - 後: どの口にもその資源を見る見え方が無い @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見え方を手放す途中で止まる
pub(crate) fn unbind(ctx: &mut Ctx<'_, '_, Dxgi>, resource: Id) -> Result<(), End> {
    let dxgi = ctx.dll();
    let context = dxgi.kept(dxgi.device_of(resource)?)?;
    let slots = dxgi.pipeline(context)?.seeing(|id| dxgi.view_of(id), resource);
    slots.into_iter().try_for_each(|slot| attach(ctx, context, slot, None))
}

/// 口 `slot` の物を `new` に替える。
///
/// # 契約
/// - 拒む: 文脈か物が無いか、前の物を消せなければ `End`
/// - 後: `new` の内の参照が一つ増え、前の物の内の参照が一つ減る @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
/// - 順序: 新しい物を持ってから前の物を手放す (同じ物でも消えない)
pub(super) fn attach(ctx: &mut Ctx<'_, '_, Dxgi>, context: Id, slot: Slot, new: Option<Id>) -> Result<(), End> {
    let Exchange { held, released } = ctx.dll_mut().pipeline_mut(context)?.exchange(slot, new);
    if let Some(held) = held {
        ctx.dll_mut().hold(held)?;
    }
    if let Some(released) = released {
        let_go(ctx, released)?;
    }
    Ok(())
}

/// 口 `slot` の物の主な面を `out` へ書き、参照を一つ増やす。
///
/// # 契約
/// - 拒む: 文脈が無いか、書けない出力先なら `End`
/// - 後: 口が空なら NULL を書く。`out` が NULL なら何もしない @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, Slot, u32) -> Result<(), End>)]
pub(super) fn hand(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, slot: Slot, out: u32) -> Result<(), End> {
    if out == 0 {
        return Ok(());
    }
    let addr = match ctx.dll().pipeline(context)?.at(slot) {
        Some(id) => {
            ctx.dll_mut().retain(id)?;
            face(ctx, id, Face::Main)?
        }
        None => 0,
    };
    put(ctx, api, out, &addr.to_le_bytes())
}

/// ゲストの `count` 個のポインタの並び。
///
/// # 契約
/// - 拒む: 読めない番地なら `End`
/// - 後: 並びの順のポインタ @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, u32) -> Result<Vec<u32>, End>)]
pub(super) fn pointers(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, list: u32, count: u32) -> Result<Vec<u32>, End> {
    let len = address::words(count).ok_or(unsupported(api, D3d11Case::BadPointer))?;
    if len == 0 {
        return Ok(Vec::new());
    }
    let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(list), len).or_unsupported(api, D3d11Case::BadPointer)?;
    Ok(bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect())
}

/// ポインタ `this` の、種類 `role` の見え方 (NULL は空)。
fn chosen(dxgi: &Dxgi, api: &'static str, this: u32, role: Role) -> Result<Option<Seen<Id>>, End> {
    if this == 0 { Ok(None) } else { dxgi.view(api, this, role).map(|(id, view)| Some((id, *view))) }
}

/// 渡された描く先 `list` の `count` 個と深さ `depth`。
///
/// # 契約
/// - 拒む: 見え方でない、8 より多い描く先、書くのを止めた深さ、読めない番地なら `End`
/// - 後: 全ての描く先の口と深さの口の並びと、描く先の数。寸法か枚か標本の数の違う組は `None` @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (DataLength, Va, ComObject)) -> Result<Option<Targets<Id>>, End>)]
fn targets(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (count, list, depth): (DataLength, Va, ComObject)) -> Result<Option<Targets<Id>>, End> {
    if count.0 > TARGETS {
        return Err(unsupported(api, D3d11Case::TargetCount));
    }
    let list = pointers(ctx, api, list.get(), count.0)?;
    let dxgi = ctx.dll();
    let slots = list.into_iter().map(|target| chosen(dxgi, api, target, Role::Target)).collect::<Result<Vec<_>, End>>()?;
    let depth = chosen(dxgi, api, depth.0, Role::Depth)?;
    let mut parts = Vec::new();
    for (_, view) in slots.iter().chain([&depth]).flatten() {
        parts.push((*view, dxgi.resource_of(view.resource)?));
    }
    match fit(&parts).ok_or(state("描く先の番が無い"))? {
        Fit::Together => Ok(Some(Targets { slots, depth, count: count.0 })),
        Fit::Differ => Ok(None),
        Fit::ReadOnly => Err(unsupported(api, D3d11Case::ReadOnlyDepth)),
    }
}

/// 渡された順番の無い見え方 `list` の、口 `start` から `count` 個。
///
/// # 契約
/// - 拒む: 見え方でない、64 個の口の外、読めない番地なら `End`
/// - 後: 口の番号と見え方の並び @test(sake::guests d3d11views::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (Index, DataLength, Va)) -> Result<Vec<(u32, Option<Seen<Id>>)>, End>)]
fn unordered(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (start, count, list): (Index, DataLength, Va)) -> Result<Vec<(u32, Option<Seen<Id>>)>, End> {
    within(api, VIEWS, (start.0, count.0))?;
    let list = pointers(ctx, api, list.get(), count.0)?;
    let dxgi = ctx.dll();
    let mut slots = Vec::new();
    for (slot, this) in (start.0..VIEWS).zip(list) {
        slots.push((slot, chosen(dxgi, api, this, Role::Unordered)?));
    }
    Ok(slots)
}

/// 口の替え方 `changes` を順に行う。
///
/// # 契約
/// - 拒む: 文脈か物が無いか、前の物を消せなければ `End`
/// - 後: 口が替わり、内の参照が合う @test(sake::guests d3d11views::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Vec<Change<Id>>) -> Result<Reply, End>)]
pub(super) fn change(ctx: &mut Ctx<'_, '_, Dxgi>, context: Id, changes: Vec<Change<Id>>) -> Result<Reply, End> {
    for (slot, new) in changes {
        attach(ctx, context, slot, new)?;
    }
    Ok(Reply::Return(0))
}

/// 書く口を結び付けた答え `placed` を行う。
///
/// # 契約
/// - 拒む: 書く口に見え方が無いか、文脈か物が無いか、前の物を消せなければ `End`
/// - 後: 口が替わるか、断って数え落としが増える @test(sake::guests d3d11random::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
fn settle(ctx: &mut Ctx<'_, '_, Dxgi>, context: Id, placed: Result<Placed<Id>, Unseen>) -> Result<Reply, End> {
    match placed.map_err(unseen)? {
        Placed::Changes(changes) => change(ctx, context, changes),
        Placed::Refused(lost) => {
            ctx.dll_mut().pipeline_mut(context)?.lose(lost);
            Ok(Reply::Return(0))
        }
    }
}

/// 書く口に見え方が無いという、内部の不変条件の違反。
const fn unseen(Unseen: Unseen) -> End {
    state("書く口の見え方が無い")
}

/// 描く先と深さ `drawn` (`None` なら残す) と、順番の無い見え方 `views` (`None` なら残す) を結び付ける。
///
/// # 契約
/// - 拒む: 書く口に見え方が無いか、前の物を消せなければ `End`
/// - 後: [`Pipeline::output`] の替え方 @test(sake::guests d3d11views::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: 口と物の組はどれでも (重なりは [`Pipeline::output`] が確かめる)
fn output(ctx: &mut Ctx<'_, '_, Dxgi>, context: Id, drawn: Option<Targets<Id>>, views: Option<Vec<(u32, Option<Seen<Id>>)>>) -> Result<Reply, End> {
    let dxgi = ctx.dll();
    let placed = dxgi.pipeline(context)?.output(|id| dxgi.view_of(id), drawn, views);
    settle(ctx, context, placed)
}

/// ID3D11DeviceContext::OMSetRenderTargets。
///
/// # 契約
/// - 拒む: 文脈と見え方でない、8 より多い描く先、書くのを止めた深さの見え方、読めない番地なら `End`
/// - 後: 寸法か枚か標本の数の違う組と、同じ番を見る二つは何も変えない。他は渡さない口が空になり、描く先の番を見るシェーダの資源は口から外れる @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va, ComObject)) -> Result<Reply, End>)]
pub(super) fn om_set_render_targets(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, list, depth): (ComObject, DataLength, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMSetRenderTargets";
    let context = ctx.dll().context(API, this.0)?;
    let Some(drawn) = targets(ctx, API, (count, list, depth))? else {
        return Ok(Reply::Return(0));
    };
    output(ctx, context, Some(drawn), Some(Vec::new()))
}

/// ID3D11DeviceContext::OMSetRenderTargetsAndUnorderedAccessViews。
///
/// # 契約
/// - 拒む: 文脈と見え方でない、8 より多い描く先、64 個の口の外、読めない番地なら `End`
/// - 後: 描く先・深さ・順番の無い見え方の口が渡した物。D3D11_KEEP_* の数なら、その側は前のまま。同じ画素を見る二つがあれば何も変えない @test(sake::guests d3d11views::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va, ComObject, Index, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn om_set_both(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, list, depth, start, many, views, counts): (ComObject, DataLength, Va, ComObject, Index, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMSetRenderTargetsAndUnorderedAccessViews";
    let context = ctx.dll().context(API, this.0)?;
    let drawn = if count.0 == KEEP {
        None
    } else {
        let Some(drawn) = targets(ctx, API, (count, list, depth))? else {
            return Ok(Reply::Return(0));
        };
        Some(drawn)
    };
    let unordered = if many.0 == KEEP {
        None
    } else {
        if counts.get() != 0 {
            pointers(ctx, API, counts.get(), many.0)?;
        }
        Some(unordered(ctx, API, (start, many, views))?)
    };
    output(ctx, context, drawn, unordered)
}

/// ID3D11DeviceContext::OMGetRenderTargetsAndUnorderedAccessViews。
///
/// # 契約
/// - 拒む: 文脈でない、8 より多い描く先、64 個の口の外、書けない出力先なら `End`
/// - 後: NULL でない出力先に、描く先・深さ・順番の無い見え方 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11views::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va, Va, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn om_get_both(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, targets, depth, start, many, views): (ComObject, DataLength, Va, Va, Index, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMGetRenderTargetsAndUnorderedAccessViews";
    within(API, VIEWS, (start.0, many.0))?;
    let context = targets_and_depth(ctx, API, (this, count, targets, depth))?;
    if views.get() != 0 {
        spread(ctx, API, context, (views.get(), many.0), |at| Slot::OutputView(Slots { start: start.0, count: 0 }.nth(at)))?;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::CSSetUnorderedAccessViews。
///
/// # 契約
/// - 拒む: 文脈と順番の無い見え方でない、64 個の口の外、読めない番地なら `End`
/// - 後: 計算の段の口がその見え方。同じ画素を見る他の読む口と書く口は空になる。同じ画素を見る二つを渡せば何も変えない @test(sake::guests d3d11views::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn cs_set_unordered_access_views(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, counts): (ComObject, Index, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::CSSetUnorderedAccessViews";
    let context = ctx.dll().context(API, this.0)?;
    let slots = unordered(ctx, API, (start, count, list))?;
    if counts.get() != 0 {
        pointers(ctx, API, counts.get(), count.0)?;
    }
    let dxgi = ctx.dll();
    let placed = dxgi.pipeline(context)?.compute(|id| dxgi.view_of(id), slots);
    settle(ctx, context, placed)
}

/// ID3D11DeviceContext::CSGetUnorderedAccessViews。
///
/// # 契約
/// - 拒む: 文脈でない、64 個の口の外、書けない出力先なら `End`
/// - 後: 口の見え方 (参照を一つずつ増やす) か NULL を並べて書く @test(sake::guests d3d11views::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn cs_get_unordered_access_views(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, out): (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::CSGetUnorderedAccessViews";
    let context = ctx.dll().context(API, this.0)?;
    within(API, VIEWS, (start.0, count.0))?;
    spread(ctx, API, context, (out.get(), count.0), |at| Slot::ComputeView(Slots { start: start.0, count: 0 }.nth(at)))?;
    Ok(Reply::Return(0))
}

/// 描く先と深さの見え方を書く。文脈の番号を返す。
///
/// # 契約
/// - 拒む: 文脈でない、8 より多い描く先、書けない出力先なら `End`
/// - 後: NULL でない出力先に、描く先と深さの見え方 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (ComObject, DataLength, Va, Va)) -> Result<Id, End>)]
fn targets_and_depth(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (this, count, targets, depth): (ComObject, DataLength, Va, Va)) -> Result<Id, End> {
    let context = ctx.dll().context(api, this.0)?;
    if count.0 > TARGETS {
        return Err(unsupported(api, D3d11Case::TargetCount));
    }
    if targets.get() != 0 {
        spread(ctx, api, context, (targets.get(), count.0), Slot::Target)?;
    }
    hand(ctx, api, context, Slot::Depth, depth.get())?;
    Ok(context)
}

/// ID3D11DeviceContext::OMGetRenderTargets。
///
/// # 契約
/// - 拒む: 文脈でない、8 より多い描く先、書けない出力先なら `End`
/// - 後: 描く先と深さの見え方 (参照を一つずつ増やす) か NULL を書く。NULL の出力先には書かない @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn om_get_render_targets(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, targets, depth): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMGetRenderTargets";
    targets_and_depth(ctx, API, (this, count, targets, depth))?;
    Ok(Reply::Return(0))
}

/// `count` 個の口の物を `out` から並べて書く。
///
/// # 契約
/// - 拒む: 文脈が無いか、書けない出力先なら `End`
/// - 後: 番号の順の物の主な面 (参照を一つずつ増やす) か NULL @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<Dxgi>, &str, Id, (u32, u32), F) -> Result<(), End>)]
pub(super) fn spread<F: Fn(u32) -> Slot>(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, (out, count): (u32, u32), slot: F) -> Result<(), End> {
    for at in 0..count {
        let place = Table { base: out, stride: 4 }.at(at).filter(|place| *place != 0).ok_or(unsupported(api, D3d11Case::BadPointer))?;
        hand(ctx, api, context, slot(at), place)?;
    }
    Ok(())
}

/// 口の範囲を確かめる。
pub(super) fn within(api: &'static str, limit: u32, (start, count): (u32, u32)) -> Result<(), End> {
    if (Slots { start, count }).fits(limit) { Ok(()) } else { Err(unsupported(api, D3d11Case::OutsideSlots)) }
}

/// 段 `stage` のシェーダの資源を結び付ける。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、口の外、読めない番地なら `End`
/// - 後: 口がその見え方。描く先か深さに結び付けた番を見る見え方の口は空 @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Stage, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
fn set_resources(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, stage: Stage, (this, start, count, list): (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    within(api, RESOURCES, (start.0, count.0))?;
    for (slot, this) in (start.0..RESOURCES).zip(pointers(ctx, api, list.get(), count.0)?) {
        let dxgi = ctx.dll();
        let pipeline = dxgi.pipeline(context)?;
        let new = match chosen(dxgi, api, this, Role::Shader)? {
            Some((id, view)) if pipeline.readable(|id| dxgi.view_of(id), &view).map_err(unseen)? => Some(id),
            Some(_) | None => None,
        };
        attach(ctx, context, Slot::Resource(stage, slot), new)?;
    }
    Ok(Reply::Return(0))
}

/// 段 `stage` のシェーダの資源を書く。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 口の見え方 (参照を一つずつ増やす) か NULL を並べて書く @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Stage, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
fn get_resources(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, stage: Stage, (this, start, count, out): (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    within(api, RESOURCES, (start.0, count.0))?;
    spread(ctx, api, context, (out.get(), count.0), |at| Slot::Resource(stage, Slots { start: start.0, count: 0 }.nth(at)))?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::VSSetShaderResources。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、口の外、読めない番地なら `End`
/// - 後: 頂点シェーダの口がその見え方。描く先に結び付けた番を見る見え方は NULL になる @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn vs_set_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_resources(ctx, "ID3D11DeviceContext::VSSetShaderResources", Stage::Vertex, args)
}

/// ID3D11DeviceContext::HSSetShaderResources。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、口の外、読めない番地なら `End`
/// - 後: 外殻シェーダの口がその見え方。描く先に結び付けた番を見る見え方は NULL になる @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn hs_set_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_resources(ctx, "ID3D11DeviceContext::HSSetShaderResources", Stage::Hull, args)
}

/// ID3D11DeviceContext::DSSetShaderResources。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、口の外、読めない番地なら `End`
/// - 後: 領域シェーダの口がその見え方。描く先に結び付けた番を見る見え方は NULL になる @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ds_set_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_resources(ctx, "ID3D11DeviceContext::DSSetShaderResources", Stage::Domain, args)
}

/// ID3D11DeviceContext::GSSetShaderResources。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、口の外、読めない番地なら `End`
/// - 後: 形のシェーダの口がその見え方。描く先に結び付けた番を見る見え方は NULL になる @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn gs_set_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_resources(ctx, "ID3D11DeviceContext::GSSetShaderResources", Stage::Geometry, args)
}

/// ID3D11DeviceContext::PSSetShaderResources。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、口の外、読めない番地なら `End`
/// - 後: 画素シェーダの口がその見え方。描く先に結び付けた番を見る見え方は NULL になる @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ps_set_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_resources(ctx, "ID3D11DeviceContext::PSSetShaderResources", Stage::Pixel, args)
}

/// ID3D11DeviceContext::VSGetShaderResources。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 頂点シェーダの口の見え方 (参照を一つ増やす) か NULL を並べて書く @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn vs_get_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_resources(ctx, "ID3D11DeviceContext::VSGetShaderResources", Stage::Vertex, args)
}

/// ID3D11DeviceContext::HSGetShaderResources。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 外殻シェーダの口の見え方 (参照を一つ増やす) か NULL を並べて書く @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn hs_get_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_resources(ctx, "ID3D11DeviceContext::HSGetShaderResources", Stage::Hull, args)
}

/// ID3D11DeviceContext::DSGetShaderResources。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 領域シェーダの口の見え方 (参照を一つ増やす) か NULL を並べて書く @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ds_get_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_resources(ctx, "ID3D11DeviceContext::DSGetShaderResources", Stage::Domain, args)
}

/// ID3D11DeviceContext::GSGetShaderResources。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 形のシェーダの口の見え方 (参照を一つ増やす) か NULL を並べて書く @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn gs_get_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_resources(ctx, "ID3D11DeviceContext::GSGetShaderResources", Stage::Geometry, args)
}

/// ID3D11DeviceContext::PSGetShaderResources。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 画素シェーダの口の見え方 (参照を一つ増やす) か NULL を並べて書く @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ps_get_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_resources(ctx, "ID3D11DeviceContext::PSGetShaderResources", Stage::Pixel, args)
}

/// ID3D11DeviceContext::CSSetShaderResources。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、口の外、読めない番地なら `End`
/// - 後: 計算シェーダの口がその見え方。描く先に結び付けた番を見る見え方は NULL になる @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn cs_set_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_resources(ctx, "ID3D11DeviceContext::CSSetShaderResources", Stage::Compute, args)
}

/// ID3D11DeviceContext::CSGetShaderResources。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 計算シェーダの口の見え方 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn cs_get_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_resources(ctx, "ID3D11DeviceContext::CSGetShaderResources", Stage::Compute, args)
}

/// ID3D11DeviceContext::ClearState。
///
/// # 契約
/// - 拒む: 文脈でないか、物を手放せなければ `End`
/// - 後: 全ての口が空で、描く範囲と切り抜きが無く、混ぜる係数が 1・覆いが全てのビット・ステンシルの基準が 0 @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn clear_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    let context = ctx.dll().context("ID3D11DeviceContext::ClearState", this.0)?;
    for id in ctx.dll_mut().pipeline_mut(context)?.clear() {
        let_go(ctx, id)?;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::Flush — 命令はすぐに終わるので、待つ物は無い。
///
/// # 契約
/// - 拒む: 文脈でなければ `End`
/// - 後: 何も変えない @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn flush(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().context("ID3D11DeviceContext::Flush", this.0)?;
    Ok(Reply::Return(0))
}

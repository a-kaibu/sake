//! 文脈に結び付けた物: 描く先・シェーダの資源・状態・シェーダ・頂点の並び。
//!
//! 実機 (guest/d3d11use.golden): 結び付けは見せる参照の数を変えず (内の参照で生かす)、Get は見せる参照を一つ増やす。
//! 同じ番を描く先とシェーダの資源の両方には結び付けない: 描く先にするとシェーダの口から外し、描く先を見る見え方は口に入らない。

use sake_save::Save;
use sake::win::args::{ComObject, DataLength, Index};
use std::collections::{BTreeMap, BTreeSet};

use super::Kind as Child;
use sake_d3d11_core::dxbc::Stage;
use sake_d3d11_core::resource::Shape;
use super::view::View;
use sake_d3d11_core::view::Role;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::object::{Face, Id, Kind, face, let_go, put};
use sake::win::state;

/// 描く先の口の数 (D3D11_SIMULTANEOUS_RENDER_TARGET_COUNT)。
const TARGETS: u32 = 8;
/// シェーダの段ごとの資源の口の数 (D3D11_COMMONSHADER_INPUT_RESOURCE_SLOT_COUNT)。
const RESOURCES: u32 = 128;
/// 順番の無い見え方の口の数 (D3D11_1_UAV_SLOT_COUNT)。
const VIEWS: u32 = 64;
/// 今の描く先か見え方を残す数 (D3D11_KEEP_RENDER_TARGETS_AND_DEPTH_STENCIL・D3D11_KEEP_UNORDERED_ACCESS_VIEWS)。
const KEEP: u32 = u32::MAX;
/// 1.0。
const ONE: u32 = 0x3F80_0000;

/// 口。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub(crate) enum Slot {
    /// 描く先。
    #[save(1)]
    Target(#[save(1)] u32),
    /// 深さとステンシル。
    #[save(2)]
    Depth,
    /// 混ぜ方。
    #[save(3)]
    Blend,
    /// 深さとステンシルの試し方。
    #[save(4)]
    DepthState,
    /// シェーダの資源。
    #[save(5)]
    Resource(#[save(1)] Stage, #[save(2)] u32),
    /// シェーダ。
    #[save(6)]
    Shader(#[save(1)] Stage),
    /// 頂点の並び。
    #[save(7)]
    Layout,
    /// 定数のバッファ。
    #[save(8)]
    Constants(#[save(1)] Stage, #[save(2)] u32),
    /// 標本の取り方。
    #[save(9)]
    Sampler(#[save(1)] Stage, #[save(2)] u32),
    /// 頂点のバッファ。
    #[save(10)]
    Vertex(#[save(1)] u32),
    /// 番号のバッファ。
    #[save(11)]
    Index,
    /// 塗り方。
    #[save(12)]
    Raster,
    /// 流し出す先のバッファ。
    #[save(13)]
    Stream(#[save(1)] u32),
    /// 描くかを決める条件。
    #[save(14)]
    Condition,
    /// 計算の段の、順番の無い見え方。
    #[save(15)]
    ComputeView(#[save(1)] u32),
    /// 描く先と並べる、順番の無い見え方。
    #[save(16)]
    OutputView(#[save(1)] u32),
}

impl Slot {
    /// 画素の段の書く口としての番号 (描く先と順番の無い見え方は、同じ番を分け合う)。
    ///
    /// # 契約
    /// - 拒む: 描く先でも、描く先と並べる見え方でもなければ `None` @test(sake::guests d3d11views::the_default_host_matches_windows)
    /// - 後: その番号 @test(sake::guests d3d11views::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (写すだけ)
    const fn shared_place(self) -> Option<u32> {
        match self {
            Slot::Target(at) | Slot::OutputView(at) => Some(at),
            Slot::Depth | Slot::Blend | Slot::DepthState | Slot::Resource(..) | Slot::Shader(_) | Slot::Layout | Slot::Constants(..) | Slot::Sampler(..) | Slot::Vertex(_) | Slot::Index | Slot::Raster | Slot::Stream(_) | Slot::Condition | Slot::ComputeView(_) => None,
        }
    }
}

/// 文脈の状態。
#[derive(Debug, Save)]
pub(crate) struct Pipeline {
    /// 口に結び付けた物 (内の参照を一つずつ持つ)。
    #[save(1)]
    bound: BTreeMap<Slot, Id>,
    /// 描く範囲 (D3D11_VIEWPORT の語)。
    #[save(2)]
    pub(super) viewports: Vec<[u32; 6]>,
    /// 切り抜き (D3D11_RECT の語)。
    #[save(3)]
    pub(super) scissors: Vec<[u32; 4]>,
    /// 混ぜる係数 (float の語)。
    #[save(4)]
    pub(super) factor: [u32; 4],
    /// 標本の覆い。
    #[save(5)]
    pub(super) mask: u32,
    /// ステンシルの基準。
    #[save(6)]
    pub(super) reference: u32,
    /// 定数のバッファの見せる範囲 (最初の定数と数)。無ければ全体。
    #[save(7)]
    pub(super) ranges: BTreeMap<(Stage, u32), [u32; 2]>,
    /// 頂点のバッファの歩幅とずれ。無ければどちらも 0。
    #[save(8)]
    pub(super) vertices: BTreeMap<u32, [u32; 2]>,
    /// 番号のバッファの形とずれ。
    #[save(9)]
    pub(super) index: [u32; 2],
    /// 頂点のつなぎ方 (D3D11_PRIMITIVE_TOPOLOGY)。
    #[save(10)]
    pub(super) topology: u32,
    /// 条件がこの値なら描かない。
    #[save(11)]
    pub(super) expected: u32,
    /// 始めて終えていない、描いた数を数える問い合わせ。
    #[save(12)]
    pub(super) counting: BTreeSet<Id>,
}

impl Default for Pipeline {
    fn default() -> Pipeline {
        Pipeline {
            bound: BTreeMap::new(),
            viewports: Vec::new(),
            scissors: Vec::new(),
            factor: [ONE; 4],
            mask: u32::MAX,
            reference: 0,
            ranges: BTreeMap::new(),
            vertices: BTreeMap::new(),
            index: [0; 2],
            topology: 0,
            expected: 0,
            counting: BTreeSet::new(),
        }
    }
}

impl Pipeline {
    /// 口 `slot` に結び付いた物。
    ///
    /// # 契約
    /// - 拒む: 空なら `None`
    /// - 後: 結び付いた物の番号 @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) fn at(&self, slot: Slot) -> Option<Id> {
        self.bound.get(&slot).copied()
    }

    /// 0 番の描く先の他に、書く先が結び付いているか。
    ///
    /// # 契約
    /// - 後: 1 番より後の描く先か、順番の無い見え方があれば真 @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) fn several_outputs(&self) -> bool {
        self.bound.keys().any(|slot| matches!(slot, Slot::Target(1..) | Slot::OutputView(_)))
    }

    /// 結び付けた全ての物。
    pub(crate) fn all(&self) -> Vec<Id> {
        self.bound.values().copied().collect()
    }

    /// 描く先と深さ (`drawn`) か、描く先と並べる順番の無い見え方の、今の口と物。
    ///
    /// # 契約
    /// - 後: 口の順の並び @test(sake::guests d3d11views::the_default_host_matches_windows)
    fn outputs_of(&self, drawn: bool) -> Vec<(Slot, Id)> {
        let mut found = Vec::new();
        for (slot, id) in &self.bound {
            if if drawn { matches!(slot, Slot::Target(_) | Slot::Depth) } else { matches!(slot, Slot::OutputView(_)) } {
                found.push((*slot, *id));
            }
        }
        found
    }

    /// 資源 `id` を直に結び付けた口のうち、`pick` の選んだ口。
    ///
    /// # 契約
    /// - 後: 口の並び @test(sake::guests d3d11slots::the_default_host_matches_windows)
    pub(super) fn holding<F: Fn(Slot) -> bool>(&self, id: Id, pick: F) -> Vec<Slot> {
        let mut found = Vec::new();
        for (slot, other) in &self.bound {
            if *other == id && pick(*slot) {
                found.push(*slot);
            }
        }
        found
    }
}

impl Dxgi {
    /// 番号 `id` の文脈の状態。
    pub(super) fn pipeline(&self, id: Id) -> Result<&Pipeline, End> {
        let Kind::Child(Child::Context(pipeline)) = &self.object(id)?.kind else {
            return Err(state("文脈でないオブジェクト"));
        };
        Ok(pipeline)
    }

    /// [`Dxgi::pipeline`] の書き換えられる形。
    pub(super) fn pipeline_mut(&mut self, id: Id) -> Result<&mut Pipeline, End> {
        let Kind::Child(Child::Context(pipeline)) = &mut self.object_mut(id)?.kind else {
            return Err(state("文脈でないオブジェクト"));
        };
        Ok(pipeline)
    }

    /// 見え方 `view` と重なる番を見る、`pick` の選んだ口。
    ///
    /// # 契約
    /// - 拒む: 文脈でなければ内部の不変条件の違反
    /// - 後: 重なる見え方の口の並び @test(sake::guests d3d11use::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    fn overlapping<F: Fn(Slot) -> bool>(&self, context: Id, view: &View, pick: F) -> Result<Vec<Slot>, End> {
        let mut found = Vec::new();
        for (slot, id) in &self.pipeline(context)?.bound {
            if pick(*slot) && self.view_of(*id).is_some_and(|other| other.overlaps(view)) {
                found.push(*slot);
            }
        }
        Ok(found)
    }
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
    let mut slots = Vec::new();
    for (slot, id) in &dxgi.pipeline(context)?.bound {
        if dxgi.view_of(*id).is_some_and(|view| view.resource == resource) {
            slots.push(*slot);
        }
    }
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
    let bound = &mut ctx.dll_mut().pipeline_mut(context)?.bound;
    let old = match new {
        Some(new) => bound.insert(slot, new),
        None => bound.remove(&slot),
    };
    if old == new {
        return Ok(());
    }
    if let Some(new) = new {
        ctx.dll_mut().hold(new)?;
    }
    old.map_or(Ok(()), |old| let_go(ctx, old))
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
    let addr = match ctx.dll().pipeline(context)?.bound.get(&slot).copied() {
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
    let len = usize::try_from(count).ok().and_then(|count| count.checked_mul(4)).ok_or(unsupported(api, D3d11Case::BadPointer))?;
    if len == 0 {
        return Ok(Vec::new());
    }
    let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(list), len).or_unsupported(api, D3d11Case::BadPointer)?;
    Ok(bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect())
}

/// ポインタ `this` の、種類 `role` の見え方 (NULL は空)。
fn chosen(dxgi: &Dxgi, api: &'static str, this: u32, role: Role) -> Result<Option<Id>, End> {
    if this == 0 { Ok(None) } else { dxgi.view(api, this, role).map(|(id, _)| Some(id)) }
}

/// 描く先と深さの見え方の寸法が合うか。
///
/// # 契約
/// - 拒む: 見え方の番が無ければ内部の不変条件の違反、寸法が同じで枚か標本の数が違えば `End`
/// - 後: 全ての見え方の資源の次元と幅と高さが同じなら真 @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11lines::the_default_host_matches_windows) @test(sake::guests d3d11buffers::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 見え方の並びはどれでも (表を引くだけ)
fn matched(dxgi: &Dxgi, api: &'static str, views: &[Id]) -> Result<bool, End> {
    let mut sizes = Vec::new();
    for id in views {
        let view = dxgi.view_of(*id).ok_or(state("描く先の見え方が無い"))?;
        let resource = dxgi.resource_of(view.resource)?;
        let part = resource.at(view.range.mips.0, 0).ok_or(state("描く先の番が無い"))?;
        let ([width, height, _], layers) = (part.level.size, view.range.slices.1);
        // バッファの幅は見える要素の数。
        let (width, layers) = if resource.shape == Shape::Buffer { (layers, 1) } else { (width, layers) };
        sizes.push(((resource.shape, width, height), (layers, resource.samples)));
    }
    let Some(((first, layers), rest)) = sizes.split_first() else {
        return Ok(true);
    };
    if rest.iter().any(|(size, _)| size != first) {
        return Ok(false);
    }
    if rest.iter().any(|(_, other)| other != layers) { Err(unsupported(api, D3d11Case::TargetLayers)) } else { Ok(true) }
}

/// 書く口か。
///
/// # 契約
/// - 後: 描く先・深さ・順番の無い見え方の口なら真 @test(sake::guests d3d11views::the_default_host_matches_windows)
const fn written(slot: Slot) -> bool {
    matches!(slot, Slot::Target(_) | Slot::Depth | Slot::ComputeView(_) | Slot::OutputView(_))
}

/// 見え方の並び `views` に、重なる番を見る二つがあるか。
///
/// # 契約
/// - 拒む: 見え方でない番号があれば内部の不変条件の違反
/// - 後: 二つがあれば真 @test(sake::guests d3d11views::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn doubled(dxgi: &Dxgi, views: &[Id]) -> Result<bool, End> {
    for (at, id) in views.iter().enumerate() {
        let view = dxgi.view_of(*id).ok_or(state("結び付ける見え方が無い"))?;
        if views.iter().take(at).any(|other| dxgi.view_of(*other).is_some_and(|other| other.overlaps(view))) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 口の並び `slots` を結び付け、同じ画素を見る、`pick` の選んだ口を空にする。
///
/// # 契約
/// - 拒む: 文脈か見え方でない番号か、前の物を消せなければ `End`
/// - 後: 並びの口が渡した物で、`pick` の選んだどの口にも、重なる番を見る見え方が無い。同じ画素を見る二つがあれば何も変えない @test(sake::guests d3d11views::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: 選び方は呼ぶ側の閉包 (口の集まりはどれでも)
#[flux_rs::spec(fn<F>(&mut Ctx<Dxgi>, Id, &[(Slot, Option<Id>)], F) -> Result<(), End>)]
fn place<F: Fn(Slot) -> bool>(ctx: &mut Ctx<'_, '_, Dxgi>, context: Id, slots: &[(Slot, Option<Id>)], pick: F) -> Result<(), End> {
    let new: Vec<Id> = slots.iter().filter_map(|(_, id)| *id).collect();
    if doubled(ctx.dll(), &new)? {
        return Ok(());
    }
    for id in new {
        let dxgi = ctx.dll();
        let view = dxgi.view_of(id).ok_or(state("結び付ける見え方が無い"))?;
        for slot in dxgi.overlapping(context, view, &pick)? {
            attach(ctx, context, slot, None)?;
        }
    }
    for (slot, id) in slots {
        attach(ctx, context, *slot, *id)?;
    }
    Ok(())
}

/// 描く先の口の並び (残りの口は空) と深さの口。
type Targets = (Vec<(Slot, Option<Id>)>, u32);

/// 渡された描く先 `list` の `count` 個と深さ `depth`。
///
/// # 契約
/// - 拒む: 見え方でない、8 より多い描く先、枚か標本の数の違う組、書くのを止めた深さ、読めない番地なら `End`
/// - 後: 全ての描く先の口と深さの口の並びと、描く先の数。寸法の違う組は `None` @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (DataLength, Va, ComObject)) -> Result<Option<Targets>, End>)]
fn targets(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (count, list, depth): (DataLength, Va, ComObject)) -> Result<Option<Targets>, End> {
    if count.0 > TARGETS {
        return Err(unsupported(api, D3d11Case::TargetCount));
    }
    let list = pointers(ctx, api, list.get(), count.0)?;
    let dxgi = ctx.dll();
    let mut slots = Vec::new();
    for (slot, target) in (0..TARGETS).zip(list.into_iter().chain(core::iter::repeat(0))) {
        slots.push((Slot::Target(slot), chosen(dxgi, api, target, Role::Target)?));
    }
    slots.push((Slot::Depth, chosen(dxgi, api, depth.0, Role::Depth)?));
    let views: Vec<Id> = slots.iter().filter_map(|(_, id)| *id).collect();
    if !matched(dxgi, api, &views)? {
        return Ok(None);
    }
    if views.iter().any(|id| dxgi.view_of(*id).is_some_and(View::read_only)) {
        return Err(unsupported(api, D3d11Case::ReadOnlyDepth));
    }
    if doubled(dxgi, &views)? {
        return Err(unsupported(api, D3d11Case::TargetTwice));
    }
    Ok(Some((slots, count.0)))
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (Index, DataLength, Va)) -> Result<Vec<(u32, Option<Id>)>, End>)]
fn unordered(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (start, count, list): (Index, DataLength, Va)) -> Result<Vec<(u32, Option<Id>)>, End> {
    within(api, VIEWS, (start.0, count.0))?;
    let list = pointers(ctx, api, list.get(), count.0)?;
    let dxgi = ctx.dll();
    let mut slots = Vec::new();
    for (slot, this) in (start.0..VIEWS).zip(list) {
        slots.push((slot, chosen(dxgi, api, this, Role::Unordered)?));
    }
    Ok(slots)
}

/// 描く先と深さ `drawn` (`None` なら残す) と、順番の無い見え方 `views` (`None` なら残す) を結び付ける。
///
/// # 契約
/// - 拒む: 残す口と新しい口が同じ番か同じ画素を使う、測っていない重なり方なら `End`
/// - 後: 描く先の口・深さの口・見え方の口が渡した物 (残りは空)。見え方と番の重なる描く先の口は空。同じ画素を見る二つがあれば何も変えない。同じ画素を読む口と、計算の段の書く口は空になる @test(sake::guests d3d11views::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: 口と物の組はどれでも (重なりはここで確かめる)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, Option<Targets>, Option<Vec<(u32, Option<Id>)>>) -> Result<Reply, End>)]
fn output(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, drawn: Option<Targets>, views: Option<Vec<(u32, Option<Id>)>>) -> Result<Reply, End> {
    let kept = match (&drawn, &views) {
        (None, None) => return Ok(Reply::Return(0)),
        (Some(_), Some(_)) => Vec::new(),
        (None, Some(_)) | (Some(_), None) => ctx.dll().pipeline(context)?.outputs_of(drawn.is_none()),
    };
    let mut slots = Vec::new();
    let first = views.iter().flatten().map(|(slot, _)| *slot).min().unwrap_or(VIEWS);
    let end = views.iter().flatten().map(|(slot, _)| slot.saturating_add(1)).max().unwrap_or(VIEWS);
    if let Some((targets, count)) = drawn {
        if first < count && end < count {
            return Err(unsupported(api, D3d11Case::SharedSlots));
        }
        for (slot, id) in targets {
            let covered = matches!(slot, Slot::Target(at) if at >= first);
            slots.push((slot, if covered { None } else { id }));
        }
    }
    if let Some(views) = views {
        for (slot, _) in ctx.dll().pipeline(context)?.outputs_of(false) {
            slots.push((slot, None));
        }
        for (slot, id) in views {
            slots.push((Slot::OutputView(slot), id));
        }
    }
    let mut together = Vec::new();
    for (slot, id) in &slots {
        if let Some(id) = id {
            if kept.iter().any(|(old, _)| old.shared_place().is_some() && old.shared_place() == slot.shared_place()) {
                return Err(unsupported(api, D3d11Case::SharedSlots));
            }
            together.push(*id);
        }
    }
    if !kept.is_empty() {
        together.extend(kept.iter().map(|(_, id)| *id));
        if doubled(ctx.dll(), &together)? {
            return Err(unsupported(api, D3d11Case::SharedSlots));
        }
    }
    place(ctx, context, &slots, |slot| matches!(slot, Slot::Resource(..) | Slot::ComputeView(_)))?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::OMSetRenderTargets。
///
/// # 契約
/// - 拒む: 文脈と見え方でない、8 より多い描く先、同じ番を見る二つの描く先、書くのを止めた深さの見え方、枚か標本の数の違う組、読めない番地なら `End`
/// - 後: 寸法の違う組は何も変えない。他は渡さない口が空になり、描く先の番を見るシェーダの資源は口から外れる @test(sake::guests d3d11use::the_default_host_matches_windows)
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
    output(ctx, API, context, Some(drawn), Some(Vec::new()))
}

/// ID3D11DeviceContext::OMSetRenderTargetsAndUnorderedAccessViews。
///
/// # 契約
/// - 拒む: 文脈と見え方でない、8 より多い描く先、64 個の口の外、残す口と重なる新しい口、読めない番地なら `End`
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
    output(ctx, API, context, drawn, unordered)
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
        spread(ctx, API, context, (views.get(), many.0), |at| Slot::OutputView(start.0.saturating_add(at)))?;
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
    let slots: Vec<(Slot, Option<Id>)> = slots.into_iter().map(|(slot, id)| (Slot::ComputeView(slot), id)).collect();
    place(ctx, context, &slots, |slot| matches!(slot, Slot::Resource(..)) || written(slot))?;
    Ok(Reply::Return(0))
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
    spread(ctx, API, context, (out.get(), count.0), |at| Slot::ComputeView(start.0.saturating_add(at)))?;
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
        let place = at.checked_mul(4).and_then(|at| out.checked_add(at)).filter(|place| *place != 0).ok_or(unsupported(api, D3d11Case::BadPointer))?;
        hand(ctx, api, context, slot(at), place)?;
    }
    Ok(())
}

/// 口の範囲を確かめる。
pub(super) fn within(api: &'static str, limit: u32, (start, count): (u32, u32)) -> Result<(), End> {
    if start.checked_add(count).is_some_and(|end| end <= limit) { Ok(()) } else { Err(unsupported(api, D3d11Case::OutsideSlots)) }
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
        let mut new = chosen(dxgi, api, this, Role::Shader)?;
        if let Some(view) = new.and_then(|id| dxgi.view_of(id))
            && !dxgi.overlapping(context, view, written)?.is_empty()
        {
            new = None;
        }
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
    spread(ctx, api, context, (out.get(), count.0), |at| Slot::Resource(stage, start.0.saturating_add(at)))?;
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
    let old = core::mem::take(ctx.dll_mut().pipeline_mut(context)?);
    for id in old.all() {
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

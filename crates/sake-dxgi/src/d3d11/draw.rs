//! 三角形を描く方法 (Draw・DrawIndexed と、インスタンスと間接の描画)。文脈に結び付けた物を [`paint::Draw`](sake_raster::shading::paint::Draw) に写し、描く先の中身へ溜める。

use sake_d3d11_core::draw::{Elements, Run};
use sake_d3d11_core::resource::Subresource;
use sake_d3d11_core::address::Slots;
use sake_num::{Absent, OrAbsent as _};
use std::ops::Range;
use std::rc::Rc;

use sake_d3d11_core::pipeline::{Pipeline, Slot};
use sake_d3d11_core::dxbc::Stage;
use super::states::State;
use sake_d3d11_core::states::Class;
use super::store::{self, Memory};
use super::view::View;
use sake_d3d11_core::view::Dimension;
use super::Kind as Child;
use super::command::{Command, submit};
use sake_save::Save;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength, Index, Number, Offset};
use sake_d3d11_core::vertices::{Arguments, Indirect, Instance, Instances, Numbered};
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::object::Kind;
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::draw::{MOST_VERTICES, Span, bounds, depths, faces, field, listed, merge, pixels, rebased, sampler, surface, test, texels, triangles, viewport, width};
use sake_raster::shading::contents::Contents;
use sake_raster::shading::output::Depths;
use sake_raster::shading::paint::{self, Action, Element, Numbering, Stream, Slab};
use sake_raster::shading::program::Recipe;
use sake_raster::shading::texture::{Sampler, Texture};
use sake::win::state;

/// 一つの定数 (四つの語) のバイト数。
const CONSTANT: u32 = 16;

/// 描く頂点の選び方。
#[derive(Clone, Copy, Debug, Save)]
pub(crate) enum Order {
    /// 並んだ頂点の最初。
    #[save(1)]
    Run(#[save(1)] u32),
    /// 番号のバッファの中の最初と、番号に足す値。
    #[save(2)]
    Listed(#[save(1)] u32, #[save(2)] u32),
}

/// 一回の描画。
#[derive(Clone, Copy, Debug)]
pub(super) struct Call {
    /// インスタンス一つの頂点か番号の数。
    pub(super) count: u32,
    /// 頂点の選び方。
    pub(super) order: Order,
    /// インスタンス。
    pub(super) instances: Instances,
}

impl Order {
    /// 頂点の列の初めの番号のうち、SV_VertexID に数えない分 (初めの頂点か、番号に足す値)。
    const fn uncounted(self) -> u32 {
        match self {
            Self::Run(first) => first,
            Self::Listed(_, more) => more,
        }
    }
}

/// 頂点シェーダと頂点の並び。
type Shaped = (Vec<Element>, Vec<Stream>, Vec<u32>);

/// 溜めた描く命令を持てる、資源の中身。
///
/// # 契約
/// - 拒む: 資源でないか、中身がゲストのメモリにあれば `End`
/// - 後: 今の中身の写し (分け持つだけ)
#[flux_rs::spec(fn(&Dxgi, &str, Id) -> Result<Contents, End>)]
fn held(dxgi: &Dxgi, api: &'static str, id: Id) -> Result<Contents, End> {
    match &dxgi.resource_of(id)?.memory {
        Memory::Host(contents) => Ok(contents.clone()),
        Memory::Guest(_) => Err(unsupported(api, D3d11Case::DrawTarget)),
    }
}

/// 番 `slot` の資源の、塗る面と形。
///
/// # 契約
/// - 拒む: 一枚の 2D の、標本が一つの見え方でなければ `End`
/// - 後: 結び付いた見え方の資源・面・形の番号。結び付いていなければ `None` @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 形の番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(&Dxgi, &str, &Pipeline<Id>, Slot) -> Result<Option<(Id, Slab, u32)>, End>)]
fn target(dxgi: &Dxgi, api: &'static str, pipeline: &Pipeline<Id>, slot: Slot) -> Result<Option<(Id, Slab, u32)>, End> {
    let Some(id) = pipeline.at(slot) else { return Ok(None) };
    let View { resource: id, format, dimension, range, .. } = *dxgi.view_of(id).ok_or(state("描く先の見え方が無い"))?;
    let resource = dxgi.resource_of(id)?;
    let refused = || unsupported(api, D3d11Case::DrawTarget);
    if resource.samples != 1 || dimension != Dimension::Plane || range.slices.1 != 1 {
        return Err(refused());
    }
    Ok(Some((id, surface(resource, Subresource { level: range.mips.0, slice: range.slices.0 }).ok_or_else(refused)?, format)))
}

/// 段 `stage` に結び付いたシェーダの命令。
///
/// # 契約
/// - 拒む: シェーダが無いか、命令が読めなければ `End`
/// - 後: 読んだ命令 @test(sake::guests d3d11draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Dxgi, &str, &Pipeline<Id>, Stage) -> Result<Rc<Recipe>, End>)]
fn code(dxgi: &Dxgi, api: &'static str, pipeline: &Pipeline<Id>, stage: Stage) -> Result<Rc<Recipe>, End> {
    let id = pipeline.at(Slot::Shader(stage)).ok_or(unsupported(api, D3d11Case::DrawStages))?;
    let Kind::Child(Child::Shader(shader)) = &dxgi.object(id)?.kind else { return Err(state("段に結び付いたシェーダ")) };
    shader.code.as_ref().map(Rc::clone).ok_or(unsupported(api, D3d11Case::ShaderCode))
}

/// 口 `slot` に結び付いた、種類 `class` の状態の語。
///
/// # 契約
/// - 拒む: 結び付いていなければ `None`
/// - 後: 状態の説明の語 @test(sake::guests d3d11draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Dxgi, &Pipeline<Id>, Slot, Class) -> Option<&[u32]>)]
fn words<'a>(dxgi: &'a Dxgi, pipeline: &Pipeline<Id>, slot: Slot, class: Class) -> Option<&'a [u32]> {
    dxgi.state_of(pipeline.at(slot)?, class).map(|State { desc, .. }| desc.as_slice())
}

/// 資源 `id` の `span` のうち、中身の終わりまでのバイト。
///
/// # 契約
/// - 拒む: 資源でないか、読めなければ `End`
/// - 後: 中身の外の分だけ短い @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
///
/// 篩型で絞らない: 位置はどの値でも (外は読まない)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Span) -> Result<Vec<u8>, End>)]
fn part(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, span: Span) -> Result<Vec<u8>, End> {
    let whole = ctx.dll().resource_of(id)?.levels.first().ok_or(state("資源の段が無い"))?.slice;
    match span.within(whole) {
        Some(Span { offset, len }) => store::read(ctx, id, offset, len),
        None => Ok(Vec::new()),
    }
}

/// 段 `stage` の命令の読む、定数のバッファの中身。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: 口ごとの、命令の宣言した数までの定数。結び付いていない口と、見せる範囲の外は無い @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Stage, Rc<Recipe>) -> Result<paint::Program, End>)]
fn program(ctx: &mut Ctx<'_, '_, Dxgi>, context: Id, stage: Stage, code: Rc<Recipe>) -> Result<paint::Program, End> {
    let mut constants = Vec::new();
    for (slot, count) in code.constants() {
        let pipeline = ctx.dll().pipeline(context)?;
        let mut words = Vec::new();
        if let Some(id) = pipeline.at(Slot::Constants(stage, slot)) {
            let [first, shown] = pipeline.ranges.get(&(stage, slot)).copied().absent(Absent::Unset, [0, u32::MAX]);
            let bytes = part(ctx, id, Span::of(Elements { base: 0, size: CONSTANT }, Run { first, count: count.min(shown) }))?;
            for constant in bytes.as_chunks::<4>().0.as_chunks::<4>().0 {
                words.push(constant.map(u32::from_le_bytes));
            }
        }
        constants.push((slot, words));
    }
    Ok(paint::Program::new(code, constants))
}

/// 画素シェーダの読むテクスチャと取り方。
///
/// # 契約
/// - 拒む: 2D でない資源、答えを確かめていない形か取り方なら `End`
/// - 後: 口ごとのテクスチャと取り方。結び付いていない資源は `None` @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
///
/// 篩型で絞らない: 口と番号はどの値でも (引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, &Recipe) -> Result<(Vec<(u32, Texture)>, Vec<(u32, Sampler)>), End>)]
fn sheets(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, code: &Recipe) -> Result<(Vec<(u32, Texture)>, Vec<(u32, Sampler)>), End> {
    let refused = || unsupported(api, D3d11Case::DrawTexture);
    let (mut textures, mut samplers) = (Vec::new(), Vec::new());
    for &slot in code.views() {
        let dxgi = ctx.dll();
        let Some(id) = dxgi.pipeline(context)?.at(Slot::Resource(Stage::Pixel, slot)) else { continue };
        let view = dxgi.view_of(id).ok_or(state("資源の口の見え方が無い"))?;
        let ((first, count), (slice, slices)) = (view.range.mips, view.range.slices);
        let resource = dxgi.resource_of(view.resource)?;
        let texels = texels(view.format).filter(|_| view.dimension == Dimension::Plane && slices == 1 && resource.samples == 1).ok_or_else(refused)?;
        let mut levels = Vec::new();
        for mip in (Slots { start: first, count }).range() {
            levels.push(surface(resource, Subresource { level: mip, slice }).ok_or_else(refused)?);
        }
        let memory = store::contents(ctx, view.resource)?;
        textures.push((slot, Texture { memory, texels, levels }));
    }
    let dxgi = ctx.dll();
    let pipeline = dxgi.pipeline(context)?;
    for &slot in code.samplers() {
        samplers.push((slot, sampler(words(dxgi, pipeline, Slot::Sampler(Stage::Pixel, slot), Class::Sampler)).ok_or(unsupported(api, D3d11Case::DrawSampler))?));
    }
    Ok((textures, samplers))
}

/// 描く頂点の、番号 (足す値を足した後の、列の始まりから) と、列の始まりの番号。
///
/// # 契約
/// - 拒む: 三角形の並びでないつなぎ方・測っていない番号の形か幅なら `End`
/// - 後: 三つずつ三角形になる番号。帯の奇数番目の三角形は後の二つを入れ替える @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
///
/// 篩型で絞らない: 数はどの値でも (バッファの外は 0)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, u32, Order) -> Result<(Vec<u32>, u32), End>)]
fn indices(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, count: u32, order: Order) -> Result<(Vec<u32>, u32), End> {
    let refused = || unsupported(api, D3d11Case::DrawVertices);
    if count > MOST_VERTICES {
        return Err(refused());
    }
    let pipeline = ctx.dll().pipeline(context)?;
    let topology = pipeline.topology;
    let (listed, indexed) = match order {
        Order::Run(first) => (Slots { start: first, count }.wrapped(), false),
        Order::Listed(first, more) => {
            let [format, offset] = pipeline.index;
            let id = pipeline.at(Slot::Index).ok_or_else(refused)?;
            let width = width(format).ok_or_else(refused)?;
            let bytes = part(ctx, id, Span::of(Elements { base: offset, size: width.bytes() }, Run { first, count }))?;
            (listed(width, &bytes, usize::try_from(count).map_err(|_| refused())?, more), true)
        }
    };
    triangles(topology, indexed, listed).and_then(rebased).ok_or_else(refused)
}

/// 頂点シェーダの読む頂点の要素と、番号の使う頂点のバイト。
///
/// # 契約
/// - 拒む: 頂点の並びが無いのに入力がある・実体ごとの要素・答えを確かめていない形なら `End`
/// - 後: 要素と、口ごとのバイトの列。結び付いていない口は 0 を読む @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
///
/// 篩型で絞らない: 番号はどの値でも (バッファの外は読まない)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, &Recipe, (Vec<u32>, u32), Instance) -> Result<Shaped, End>)]
fn vertices(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, code: &Recipe, (indices, first): (Vec<u32>, u32), instance: Instance) -> Result<Shaped, End> {
    let refused = || unsupported(api, D3d11Case::DrawVertices);
    if !code.fed() {
        return Ok((Vec::new(), Vec::new(), indices));
    }
    let dxgi = ctx.dll();
    let layout = dxgi.pipeline(context)?.at(Slot::Layout).ok_or_else(refused)?;
    let Kind::Child(Child::Layout(places)) = &dxgi.object(layout)?.kind else { return Err(state("結び付いた頂点の並び")) };
    let places = Rc::clone(places);
    let count = indices.iter().max().map(|most| most.saturating_add(1)).absent(Absent::Empty, 0);
    let (mut elements, mut streams, mut slots): (Vec<Element>, Vec<Stream>, Vec<(u32, u32)>) = (Vec::new(), Vec::new(), Vec::new());
    for place in places.iter() {
        let field = field(place.format).ok_or_else(refused)?;
        // 同じ口でも、インスタンスごとの要素は進み方ごとに別の記録を読む。
        let key = (place.slot, if place.per_instance() { place.record(instance) } else { u32::MAX });
        let stream = if let Some(stream) = slots.iter().position(|slot| *slot == key) {
            stream
        } else {
            let pipeline = ctx.dll().pipeline(context)?;
            let [stride, offset] = pipeline.vertices.get(&place.slot).copied().absent(Absent::Unset, [0; 2]);
            if stride == 0 {
                return Err(refused());
            }
            let wanted = if place.per_instance() { Run { first: place.record(instance), count: 1 } } else { Run { first, count } };
            let bytes = match pipeline.at(Slot::Vertex(place.slot)) {
                Some(id) => part(ctx, id, Span::of(Elements { base: offset, size: stride }, wanted))?,
                None => Vec::new(),
            };
            slots.push(key);
            // インスタンスの記録は、全ての頂点が同じ所を読む。
            let step = if place.per_instance() { 0 } else { usize::try_from(stride).map_err(|_| refused())? };
            streams.push(Stream { bytes, stride: step });
            streams.len().saturating_sub(1)
        };
        elements.push(Element { register: place.register, stream, offset: usize::try_from(place.offset).map_err(|_| refused())?, field });
    }
    Ok((elements, streams, indices))
}

/// 結び付けた物で三角形を描く。
///
/// # 契約
/// - 拒む: 文脈でないか、答えを確かめていない結び付きなら `End`
/// - 後: 描く先の中身は、前の中身に描く命令を溜めたもの。頂点が無いか、頂点シェーダも描く先も深さも無ければ何も変わらない @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11deferred::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる。中身は変えない
///
/// 篩型で絞らない: 数はどの値でも (バッファの外は 0)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, ComObject, Call) -> Result<Reply, End>)]
fn draw(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, this: ComObject, Call { count, order, instances }: Call) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    if ctx.dll().detached(context)? {
        return Ok(Reply::Return(0));
    }
    let command = Command::Draw { pipeline: Box::new(ctx.dll().pipeline(context)?.clone()), count, order, instances };
    submit(ctx, api, context, command)?;
    Ok(Reply::Return(0))
}

/// 引数のバッファ `arguments` の位置 `offset` を読んで描く (実行する時の中身を読む)。
///
/// # 契約
/// - 拒む: 引数のバッファの旗が無いか、位置が 4 の倍数でないか、語がバッファに収まらなければ `End`
/// - 後: 読んだ引数の描画をした @test(sake::guests d3d11instance::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
///
/// 篩型で絞らない: 位置はどの値でも (外は読まずに止まる)
pub(super) fn render_indirect(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, arguments: Id, (offset, listed): (u32, bool)) -> Result<(), End> {
    let refused = || unsupported(api, D3d11Case::DrawVertices);
    let len = Arguments { misc: ctx.dll().resource_of(arguments)?.misc, offset, listed }.read_len().ok_or_else(refused)?;
    let bytes = part(ctx, arguments, Span { offset, len })?;
    let read = Indirect::read(listed, &bytes).ok_or_else(refused)?;
    let order = if listed { Order::Listed(read.start, read.base) } else { Order::Run(read.start) };
    render(ctx, api, context, Call { count: read.count, order, instances: read.instances })
}

/// 文脈 `context` に結び付けた物で三角形を描く。
///
/// # 契約
/// - 拒む: 答えを確かめていない結び付きなら `End`
/// - 後: 描く先の中身は、前の中身に描く命令を溜めたもの。頂点が無いか、頂点シェーダも描く先も深さも無ければ何も変わらない @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11deferred::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる。中身は変えない
///
/// 篩型で絞らない: 数はどの値でも (バッファの外は 0)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, Call) -> Result<(), End>)]
pub(super) fn render(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, call: Call) -> Result<(), End> {
    let Call { count, order, instances } = call;
    let refused = || unsupported(api, D3d11Case::DrawVertices);
    if !instances.fits(count) {
        return Err(refused());
    }
    for number in 0..instances.count {
        render_instance(ctx, api, context, (count, order), Instance { first: instances.first, number })?;
    }
    Ok(())
}

/// 一つのインスタンスを描く。
///
/// # 契約
/// - 拒む: 答えを確かめていない結び付きなら `End`
/// - 後: 描く先の中身は、前の中身に描く命令を溜めたもの @test(sake::guests d3d11instance::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる。中身は変えない
///
/// 篩型で絞らない: 数はどの値でも (バッファの外は 0)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, (u32, Order), Instance) -> Result<(), End>)]
fn render_instance(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, (count, order): (u32, Order), instance: Instance) -> Result<(), End> {
    let dxgi = ctx.dll();
    let pipeline = dxgi.pipeline(context)?;
    // 頂点シェーダも描く先も深さも無い描画は、実機では何も変えない (guest/d3d11deferred.golden)。
    if [Slot::Shader(Stage::Vertex), Slot::Target(0), Slot::Depth].iter().all(|slot| pipeline.at(*slot).is_none()) {
        return Ok(());
    }
    let stages = [Stage::Hull, Stage::Domain, Stage::Geometry].iter().any(|stage| pipeline.at(Slot::Shader(*stage)).is_some());
    if stages || !pipeline.counting.is_empty() || pipeline.at(Slot::Condition).is_some() || pipeline.at(Slot::Stream(0)).is_some() {
        return Err(unsupported(api, D3d11Case::DrawStages));
    }
    let refused = || unsupported(api, D3d11Case::DrawTarget);
    if pipeline.several_outputs() {
        return Err(refused());
    }
    let (color_id, surface, format) = target(dxgi, api, pipeline, Slot::Target(0))?.ok_or_else(refused)?;
    let deep = target(dxgi, api, pipeline, Slot::Depth)?;
    let depths = match deep {
        None => Depths::Single,
        Some((_, _, format)) => depths(format).ok_or_else(refused)?,
    };
    let pixels = pixels(format).ok_or_else(refused)?;
    let unknown = || unsupported(api, D3d11Case::DrawState);
    let merge = merge(words(dxgi, pipeline, Slot::Blend, Class::Blend), pipeline.factor, pipeline.mask, pixels).ok_or_else(unknown)?;
    let test = test(words(dxgi, pipeline, Slot::DepthState, Class::Depth), pipeline.reference, depths).ok_or_else(unknown)?;
    let faces = faces(words(dxgi, pipeline, Slot::Raster, Class::Raster)).ok_or_else(unknown)?;
    let view = pipeline.viewports.first().and_then(|words| viewport(*words)).ok_or_else(unknown)?;
    let scissor = faces.scissored.then(|| pipeline.scissors.first().copied().absent(Absent::Unset, [0; 4]));
    let bounds = bounds(&view, scissor, &surface);
    let (vertex, pixel) = (code(dxgi, api, pipeline, Stage::Vertex)?, code(dxgi, api, pipeline, Stage::Pixel)?);
    if !vertex.views().is_empty() {
        return Err(unsupported(api, D3d11Case::DrawTexture));
    }
    let alone = dxgi.resource_of(color_id)?.subs() == 1;
    let mut targets = vec![held(dxgi, api, color_id)?];
    if let Some((id, _, _)) = deep {
        targets.push(held(dxgi, api, id)?);
    }
    let indices = indices(ctx, api, context, count, order)?;
    if indices.0.is_empty() || bounds.iter().any(Range::is_empty) {
        return Ok(());
    }
    let numbering = Numbering { vertex: Numbered { first: indices.1, uncounted: order.uncounted() }.base(), instance: instance.number };
    let (elements, streams, indices) = vertices(ctx, api, context, &vertex, indices, instance)?;
    let (textures, samplers) = sheets(ctx, api, context, &pixel)?;
    let action = paint::Draw {
        vertex: program(ctx, context, Stage::Vertex, vertex)?,
        pixel: program(ctx, context, Stage::Pixel, pixel)?,
        textures, samplers, elements, streams, indices, view, bounds, numbering,
        cull: faces.cull, counter: faces.counter, clips: faces.clips,
        color: (surface, pixels),
        merge,
        deep: deep.map(|(_, surface, _)| (surface, test)),
    };
    let covers = [alone && action.covers(), false];
    // 描く先を先に手放すと、同じ描く先への次の命令は同じ列に続く。
    let ids: Vec<Id> = core::iter::once(color_id).chain(deep.map(|(id, _, _)| id)).collect();
    for id in &ids {
        store::replace(ctx.dll_mut(), *id, Contents::default())?;
    }
    for (id, contents) in ids.into_iter().zip(Contents::painted(targets, &covers, Action::Draw(Rc::new(action)))) {
        store::replace(ctx.dll_mut(), id, contents)?;
    }
    Ok(())
}

/// ID3D11DeviceContext::Draw。
///
/// # 契約
/// - 拒む: 文脈でないか、答えを確かめていない結び付きなら `End`
/// - 後: 並んだ頂点の三角形を描いた @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる。中身は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Index)) -> Result<Reply, End>)]
pub(super) fn draw_vertices(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, first): (ComObject, DataLength, Index)) -> Result<Reply, End> {
    draw(ctx, "ID3D11DeviceContext::Draw", this, Call { count: count.0, order: Order::Run(first.0), instances: Instances::ONE })
}

/// ID3D11DeviceContext::DrawIndexed。
///
/// # 契約
/// - 拒む: 文脈でないか、答えを確かめていない結び付きなら `End`
/// - 後: 番号のバッファの頂点の三角形を描いた @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる。中身は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Index, Offset)) -> Result<Reply, End>)]
pub(super) fn draw_indexed(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, first, more): (ComObject, DataLength, Index, Offset)) -> Result<Reply, End> {
    draw(ctx, "ID3D11DeviceContext::DrawIndexed", this, Call { count: count.0, order: Order::Listed(first.0, more.0), instances: Instances::ONE })
}

/// ID3D11DeviceContext::DrawInstanced。
///
/// # 契約
/// - 拒む: 文脈でないか、答えを確かめていない結び付きなら `End`
/// - 後: インスタンスごとに三角形を描いた @test(sake::guests d3d11instance::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Number, Index, Index)) -> Result<Reply, End>)]
pub(super) fn draw_instanced(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, instances, first, instance): (ComObject, DataLength, Number, Index, Index)) -> Result<Reply, End> {
    let instances = Instances { count: instances.0, first: instance.0 };
    draw(ctx, "ID3D11DeviceContext::DrawInstanced", this, Call { count: count.0, order: Order::Run(first.0), instances })
}

/// ID3D11DeviceContext::DrawIndexedInstanced。
///
/// # 契約
/// - 拒む: 文脈でないか、答えを確かめていない結び付きなら `End`
/// - 後: インスタンスごとに番号の三角形を描いた @test(sake::guests d3d11instance::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Number, Index, Offset, Index)) -> Result<Reply, End>)]
pub(super) fn draw_indexed_instanced(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, instances, first, more, instance): (ComObject, DataLength, Number, Index, Offset, Index)) -> Result<Reply, End> {
    let instances = Instances { count: instances.0, first: instance.0 };
    draw(ctx, "ID3D11DeviceContext::DrawIndexedInstanced", this, Call { count: count.0, order: Order::Listed(first.0, more.0), instances })
}

/// 間接の描画を記録するか行う。
///
/// # 契約
/// - 拒む: 文脈かバッファでなければ `End`
/// - 後: 引数のバッファの中身の描画を頼んだ @test(sake::guests d3d11instance::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
///
/// 篩型で絞らない: 位置はどの値でも (実行で確かめる)
fn indirect(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (this, buffer, offset): (ComObject, ComObject, Index), listed: bool) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    let (arguments, _) = ctx.dll().resource(api, buffer.0)?;
    if ctx.dll().detached(context)? {
        return Ok(Reply::Return(0));
    }
    let command = Command::Indirect { pipeline: Box::new(ctx.dll().pipeline(context)?.clone()), arguments, offset: offset.0, listed };
    submit(ctx, api, context, command)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::DrawInstancedIndirect。
///
/// # 契約
/// - 拒む: 文脈かバッファでなければ `End`
/// - 後: 引数のバッファの 4 語の描画をした @test(sake::guests d3d11instance::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn draw_instanced_indirect(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Index)) -> Result<Reply, End> {
    indirect(ctx, "ID3D11DeviceContext::DrawInstancedIndirect", args, false)
}

/// ID3D11DeviceContext::DrawIndexedInstancedIndirect。
///
/// # 契約
/// - 拒む: 文脈かバッファでなければ `End`
/// - 後: 引数のバッファの 5 語の描画をした @test(sake::guests d3d11instance::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn draw_indexed_instanced_indirect(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Index)) -> Result<Reply, End> {
    indirect(ctx, "ID3D11DeviceContext::DrawIndexedInstancedIndirect", args, true)
}

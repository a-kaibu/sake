//! 三角形を描く方法 (Draw・DrawIndexed と、インスタンスと間接の描画)。文脈に結び付けた物を [`paint::Draw`](sake_raster::shading::paint::Draw) に写し、描く先の中身へ溜める。

pub(crate) use sake_d3d11_core::object::commands::Order;
use smallvec::SmallVec;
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
use super::compute::read_buffers;
use sake_d3d11_core::view::Dimension;
use super::Kind as Child;
use sake::end::End;
use sake::win::api::unsupported;
use sake_d3d11_core::vertices::{Arguments, Indirect, Instance, Instances, Numbered};
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::object::Kind;
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::draw::{MOST_VERTICES, Span, bounds, unfit_volume, unfit_reach, depths, faces, field, listed, rebased, sampler, surface, test, texels, assembled, Assembly, shape, unfit, Unfit, viewport, width};
use sake_raster::shading::contents::{Contents, Targets};
use sake_raster::shading::output::Depths;
use sake_raster::shading::program::Form;
use sake_raster::shading::texture::{Surfaces, Texels};
use sake_raster::shading::paint::{self, Action, Element, Numbering, Stream, Slab};
use sake_raster::shading::program::Recipe;
use sake_raster::shading::texture::{Sampler, Texture};
use sake::win::state;
mod calls;
mod building;
mod targets;
pub(super) use calls::*;
pub(super) use building::*;
use targets::{colored, held, target, whole};

/// 一つの定数 (四つの語) のバイト数。
const CONSTANT: u32 = 16;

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

/// 頂点シェーダと頂点の並び。
type Shaped = (Vec<Element>, Vec<Stream>, Vec<u32>);

/// 口 `slot` に結び付いた、種類 `class` の状態の語。
///
/// # 契約
/// - 拒む: 結び付いていなければ `None`
/// - 後: 状態の説明の語 @test(sake::guests d3d11draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Dxgi, &Pipeline<Id>, Slot, Class) -> Option<&[u32]>)]
fn words<'a>(dxgi: &'a Dxgi, pipeline: &Pipeline<Id>, slot: Slot, class: Class) -> Option<&'a [u32]> {
    dxgi.state_of(pipeline.at(slot)?, class).map(|State { desc, .. }| desc.as_slice())
}

/// 描く頂点の、番号 (足す値を足した後の、列の始まりから) と、列の始まりの番号。
///
/// # 契約
/// - 拒む: 点・線・三角形の並びと帯でないつなぎ方・測っていない番号の形か幅なら `End`
/// - 後: 図形ごとに並べた番号と、図形の種類 @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, u32, Order) -> Result<((Vec<u32>, u32), Assembly), End>)]
fn indices(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, count: u32, order: Order) -> Result<((Vec<u32>, u32), Assembly), End> {
    let refused = || unsupported(api, D3d11Case::DrawVertices);
    if count > MOST_VERTICES {
        return Err(refused());
    }
    let pipeline = ctx.dll().pipeline(context)?;
    let topology = pipeline.topology;
    let runs = match order {
        Order::Run(first) => vec![Slots { start: first, count }.wrapped()],
        Order::Listed(first, more) => {
            let [format, offset] = pipeline.index;
            let id = pipeline.at(Slot::Index).ok_or_else(refused)?;
            let width = width(format).ok_or_else(refused)?;
            let bytes = part(ctx, id, Span::of(Elements { base: offset, size: width.bytes() }, Run { first, count }))?;
            listed(width, &bytes, usize::try_from(count).map_err(|_| refused())?, more)
        }
    };
    let (listed, assembly) = assembled(topology, &runs).ok_or_else(refused)?;
    Ok((rebased(listed).ok_or_else(refused)?, assembly))
}

/// 頂点シェーダの読む頂点の要素と、番号の使う頂点のバイト。
///
/// # 契約
/// - 拒む: 頂点の並びが無いのに入力がある・実体ごとの要素・答えを確かめていない形なら `End`
/// - 後: 要素と、口ごとのバイトの列。結び付いていない口は 0 を読む @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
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

/// 文脈 `context` に結び付けた物で三角形を描く。
///
/// # 契約
/// - 拒む: 答えを確かめていない結び付きなら `End`
/// - 後: 描く先の中身は、前の中身に描く命令を溜めたもの。頂点が無いか、頂点シェーダも描く先も深さも無ければ何も変わらない @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11deferred::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる。中身は変えない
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
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる。中身は変えない
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, (u32, Order), Instance) -> Result<(), End>)]
fn render_instance(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, (count, order): (u32, Order), instance: Instance) -> Result<(), End> {
    let dxgi = ctx.dll();
    let pipeline = dxgi.pipeline(context)?;
    // 書く先の無い描画は、実機では何も変えない (guest/d3d11deferred.golden・d3d11keyeddraw.golden)。
    if pipeline.writes_nothing() && pipeline.counting.is_empty() {
        return Ok(());
    }
    let stages = [Stage::Hull, Stage::Domain, Stage::Geometry].iter().any(|stage| pipeline.at(Slot::Shader(*stage)).is_some());
    if stages || !pipeline.counting.is_empty() || pipeline.at(Slot::Condition).is_some() || pipeline.at(Slot::Stream(0)).is_some() {
        return Err(unsupported(api, D3d11Case::DrawStages));
    }
    let refused = || unsupported(api, D3d11Case::DrawTarget);
    if pipeline.writes_views() {
        return Err(refused());
    }
    let colored = colored(dxgi, api, pipeline)?;
    let deep = target(dxgi, api, pipeline, Slot::Depth)?;
    // 色の描く先が無ければ、深さの面の大きさに描く。
    let surface = colored.surface().or_else(|| deep.map(|(_, surface, _)| surface)).ok_or_else(refused)?;
    let depths = match deep {
        None => Depths::Single,
        Some((_, _, format)) => depths(format).ok_or_else(refused)?,
    };
    let unknown = || unsupported(api, D3d11Case::DrawState);
    let test = test(words(dxgi, pipeline, Slot::DepthState, Class::Depth), pipeline.reference, depths).ok_or_else(unknown)?;
    let faces = faces(words(dxgi, pipeline, Slot::Raster, Class::Raster), depths).ok_or_else(unknown)?;
    let view = pipeline.viewports.first().and_then(|words| viewport(*words)).ok_or_else(unknown)?;
    let scissor = faces.scissored.then(|| pipeline.scissors.first().copied().absent(Absent::Unset, [0; 4]));
    let bounds = bounds(&view, scissor, &surface);
    let vertex = code(dxgi, api, pipeline, Stage::Vertex)?;
    // 深さだけの描画は、画素シェーダーが無くてもよい。
    let pixel = if colored.colors.is_empty() && pipeline.at(Slot::Shader(Stage::Pixel)).is_none() { Rc::new(Recipe::nothing(sake_raster::shading::program::Stage::Pixel)) } else { code(dxgi, api, pipeline, Stage::Pixel)? };
    // 描く先は色の中身の順、在れば深さ。
    let ids: SmallVec<[Id; 2]> = colored.planes.iter().copied().chain(deep.map(|(id, _, _)| id)).collect();
    // 描画が覆えるのは一つの面だけの資源。
    let alone = colored.planes.iter().map(|id| whole(dxgi, *id)).collect::<Result<SmallVec<[bool; 2]>, _>>()?;
    let targets = ids.iter().map(|id| held(dxgi, api, *id)).collect::<Result<Targets, _>>()?;
    let (indices, assembly) = indices(ctx, api, context, count, order)?;
    let shape = shape(assembly, &faces).ok_or_else(|| unsupported(api, D3d11Case::DrawState))?;
    if indices.0.is_empty() || bounds.iter().any(Range::is_empty) {
        return Ok(());
    }
    let numbering = Numbering { vertex: Numbered { first: indices.1, uncounted: order.uncounted() }.base(), instance: instance.number };
    let (elements, streams, indices) = vertices(ctx, api, context, &vertex, indices, instance)?;
    let (mut textures, samplers) = sheets(ctx, api, context, (Stage::Pixel, &pixel))?;
    let (vertex_textures, vertex_samplers) = sheets(ctx, api, context, (Stage::Vertex, &vertex))?;
    // 標本を写すだけのシェーダーで 8 ビットの描く先へ混ぜずに書くと、端数を切り捨てる (guest/d3d11filterfine.golden)。
    let truncates = pixel.passes_through() && colored.truncating();
    for (_, texture) in &mut textures {
        texture.truncates = truncates;
    }
    let vertex_buffers = read_buffers(ctx, api, context, (Stage::Vertex, &vertex))?;
    let pixel_buffers = read_buffers(ctx, api, context, (Stage::Pixel, &pixel))?;
    let action = paint::Draw {
        vertex: program(ctx, context, Stage::Vertex, vertex)?.reading(vertex_buffers),
        pixel: program(ctx, context, Stage::Pixel, pixel)?.reading(pixel_buffers),
        textures, samplers, vertex_textures, vertex_samplers, elements, streams, indices, view, bounds, numbering,
        cull: faces.cull, counter: faces.counter, clips: faces.clips, bias: faces.bias, shape,
        colors: colored.colors,
        alpha_coverage: colored.alpha_coverage,
        deep: deep.map(|(_, surface, _)| (surface, test)),
    };
    let covers: SmallVec<[bool; 2]> = (0..ids.len()).map(|at| alone.get(at).copied().absent(Absent::PastEnd, false) && action.covers(at)).collect();
    // 描く先を先に手放すと、同じ描く先への次の命令は同じ列に続く。
    for id in &ids {
        store::replace(ctx.dll_mut(), *id, Contents::default())?;
    }
    for (id, contents) in ids.into_iter().zip(Contents::painted(targets, &covers, Action::Draw(Rc::new(action)))) {
        store::replace(ctx.dll_mut(), id, contents)?;
    }
    Ok(())
}

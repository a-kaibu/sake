//! 三角形を描く方法 (Draw・DrawIndexed と、インスタンスと間接の描画)。文脈に結び付けた物を [`paint::Draw`](sake_raster::shading::paint::Draw) に写し、描く先の中身へ溜める。

pub(crate) use sake_d3d11_core::object::commands::Order;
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
use sake::end::End;
use sake::win::api::unsupported;
use sake_d3d11_core::vertices::{Arguments, Indirect, Instance, Instances, Numbered};
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::object::Kind;
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::draw::{MOST_VERTICES, Span, bounds, unfit_volume, unfit_reach, depths, faces, field, listed, merge, pixels, rebased, sampler, surface, test, texels, triangles, unfit, Unfit, viewport, width};
use sake_raster::shading::contents::Contents;
use sake_raster::shading::output::Depths;
use sake_raster::shading::program::Form;
use sake_raster::shading::texture::{Surfaces, Texels};
use sake_raster::shading::paint::{self, Action, Element, Numbering, Pixels, Stream, Slab};
use sake_raster::shading::program::Recipe;
use sake_raster::shading::texture::{Sampler, Texture};
use sake::win::state;
mod calls;
mod building;
pub(super) use calls::*;
pub(super) use building::*;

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
/// - 拒む: 2D かその枚の並びか立体の、標本が一つの見え方でなければ `End`
/// - 後: 結び付いた見え方の資源・面・形の番号。結び付いていないか、錠を持たない深さは `None` @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11keyeddraw::the_default_host_matches_windows) @test(sake::guests d3d11layers::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Dxgi, &str, &Pipeline<Id>, Slot) -> Result<Option<(Id, Slab, u32)>, End>)]
fn target(dxgi: &Dxgi, api: &'static str, pipeline: &Pipeline<Id>, slot: Slot) -> Result<Option<(Id, Slab, u32)>, End> {
    let Some(id) = pipeline.at(slot).filter(|view| slot != Slot::Depth || !dxgi.view_locked_out(*view)) else { return Ok(None) };
    let View { resource: id, format, dimension, range, .. } = *dxgi.view_of(id).ok_or(state("描く先の見え方が無い"))?;
    let resource = dxgi.resource_of(id)?;
    let refused = || unsupported(api, D3d11Case::DrawTarget);
    // 幾何の段が無ければ、書くのは見え方の最初の枚 (立体は最初の奥行き) だけ (guest/d3d11layers.golden)。
    let (slice, z) = match dimension {
        Dimension::Plane | Dimension::Planes => (range.slices.0, 0),
        Dimension::Volume => (0, range.slices.0),
        Dimension::Elements | Dimension::Extended | Dimension::Line | Dimension::Lines | Dimension::Sampled | Dimension::Cube | Dimension::Cubes | Dimension::SampledArray => return Err(refused()),
    };
    if resource.samples != 1 {
        return Err(refused());
    }
    let part = resource.at(Subresource { level: range.mips.0, slice }).and_then(|part| part.deeper(z));
    Ok(Some((id, part.and_then(surface).ok_or_else(refused)?, format)))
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

/// 描く頂点の、番号 (足す値を足した後の、列の始まりから) と、列の始まりの番号。
///
/// # 契約
/// - 拒む: 三角形の並びでないつなぎ方・測っていない番号の形か幅なら `End`
/// - 後: 三つずつ三角形になる番号。帯の奇数番目の三角形は後の二つを入れ替える @test(sake::guests d3d11draw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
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
    if pipeline.several_outputs() {
        return Err(refused());
    }
    let color = target(dxgi, api, pipeline, Slot::Target(0))?;
    let deep = target(dxgi, api, pipeline, Slot::Depth)?;
    // 色の描く先が無ければ、深さの面の大きさに描く。
    let surface = color.or(deep).map(|(_, surface, _)| surface).ok_or_else(refused)?;
    let depths = match deep {
        None => Depths::Single,
        Some((_, _, format)) => depths(format).ok_or_else(refused)?,
    };
    let unknown = || unsupported(api, D3d11Case::DrawState);
    let color = match color {
        Some((id, surface, format)) => {
            let pixels = pixels(format).ok_or_else(refused)?;
            let merge = merge(words(dxgi, pipeline, Slot::Blend, Class::Blend), pipeline.factor, pipeline.mask, pixels).ok_or_else(unknown)?;
            Some((id, paint::Coloring { surface, pixels, merge }))
        }
        None => None,
    };
    let test = test(words(dxgi, pipeline, Slot::DepthState, Class::Depth), pipeline.reference, depths).ok_or_else(unknown)?;
    let faces = faces(words(dxgi, pipeline, Slot::Raster, Class::Raster)).ok_or_else(unknown)?;
    let view = pipeline.viewports.first().and_then(|words| viewport(*words)).ok_or_else(unknown)?;
    let scissor = faces.scissored.then(|| pipeline.scissors.first().copied().absent(Absent::Unset, [0; 4]));
    let bounds = bounds(&view, scissor, &surface);
    let vertex = code(dxgi, api, pipeline, Stage::Vertex)?;
    // 深さだけの描画は、画素シェーダーが無くてもよい。
    let pixel = if color.is_none() && pipeline.at(Slot::Shader(Stage::Pixel)).is_none() { Rc::new(Recipe::nothing(sake_raster::shading::program::Stage::Pixel)) } else { code(dxgi, api, pipeline, Stage::Pixel)? };
    if !vertex.views().is_empty() {
        return Err(unsupported(api, D3d11Case::DrawTexture));
    }
    let alone = match &color {
        // 描画が覆えるのは一つの面だけ。
        Some((id, _)) => {
            let resource = dxgi.resource_of(*id)?;
            resource.subs() == 1 && resource.levels.iter().all(|level| level.size[2] == 1)
        }
        None => false,
    };
    // 描く先は色、在れば深さの順。
    let ids: Vec<Id> = color.iter().map(|(id, _)| *id).chain(deep.map(|(id, _, _)| id)).collect();
    let targets = ids.iter().map(|id| held(dxgi, api, *id)).collect::<Result<Vec<_>, _>>()?;
    let indices = indices(ctx, api, context, count, order)?;
    if indices.0.is_empty() || bounds.iter().any(Range::is_empty) {
        return Ok(());
    }
    let numbering = Numbering { vertex: Numbered { first: indices.1, uncounted: order.uncounted() }.base(), instance: instance.number };
    let (elements, streams, indices) = vertices(ctx, api, context, &vertex, indices, instance)?;
    let (mut textures, samplers) = sheets(ctx, api, context, &pixel)?;
    // 標本を写すだけのシェーダーで 8 ビットの描く先へ混ぜずに書くと、端数を切り捨てる (guest/d3d11filterfine.golden)。
    let truncates = pixel.passes_through() && color.as_ref().is_some_and(|(_, coloring)| matches!(coloring.pixels, Pixels::Rgba | Pixels::Bgra) && coloring.merge.mixes.is_none() && coloring.merge.logic.is_none());
    for (_, texture) in &mut textures {
        texture.truncates = truncates;
    }
    let action = paint::Draw {
        vertex: program(ctx, context, Stage::Vertex, vertex)?,
        pixel: program(ctx, context, Stage::Pixel, pixel)?,
        textures, samplers, elements, streams, indices, view, bounds, numbering,
        cull: faces.cull, counter: faces.counter, clips: faces.clips,
        color: color.map(|(_, coloring)| coloring),
        deep: deep.map(|(_, surface, _)| (surface, test)),
    };
    let covers: Vec<bool> = (0..ids.len()).map(|at| at == 0 && alone && action.covers()).collect();
    // 描く先を先に手放すと、同じ描く先への次の命令は同じ列に続く。
    for id in &ids {
        store::replace(ctx.dll_mut(), *id, Contents::default())?;
    }
    for (id, contents) in ids.into_iter().zip(Contents::painted(targets, &covers, Action::Draw(Rc::new(action)))) {
        store::replace(ctx.dll_mut(), id, contents)?;
    }
    Ok(())
}

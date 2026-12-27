//! 画面の固定小数点の頂点を、線分・三角形として描画先の帯へ走査する。

use sake_ddraw_core::buffers::Run;
use sake_num::{Absent, OrAbsent as _};
use sake_raster::geom::{Point, Size};
use sake_ddraw_core::texels::{Stage, texstate_default};
use sake_num::Clamped;
use crate::ddraw::cases::DdrawCase;
use super::super::api::{DD_OK, surface};
use super::super::Surface;
use super::super::refs::{drop_ref, retain};
use sake_raster::surface::plane::{Plane, Rect};
use sake_ddraw_core::vertices::{picked, twice_area, unpicked, vertices};
use sake_raster::soft3d::output::{Deep, Depth};
use sake_raster::soft3d::paint::{Fill, Pipe, Shading, rasterize_line, rasterize_point, rasterize_polygon};
use sake_raster::soft3d::vertex::Vertex;
use super::super::transfer::{read_band, write_band};
use sake_ddraw_core::figures::Figures;
use sake_ddraw_core::states::{alpha_test_of, blend_of, fill_of, fog_of, shading_of};
use sake_ddraw_core::creation::DDPF_STENCILBUFFER;
use sake_ddraw_core::depth::{HalDepth, Tests, tests_of};
use sake_ddraw_core::hal::PixelMasks;
use super::image::Image;
use sake_raster::soft3d::{Beyond, range};
use sake_raster::soft3d::clip::{ClipVertex, Screen};
use sake_raster::soft3d::range::{Corner, Side};
use sake_ddraw_core::tracking::{Drawn, Status, Tracked, after_projected, after_screen};
use super::{device7, device7_mut};
use super::early::any_early_mut;
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::{Reply, state};

/// 描くときに読み書きする深度の面の形式。16 ビット、32 ビット、ステンシル付きの 24 ビットのほかは、描いた値を Windows と比べていない。
pub(super) fn drawn_depth(surface: &Surface, api: &'static str) -> Result<Deep, End> {
    match (surface.described.flags, surface.described.bits) {
        (0x400, 16) => Ok(Deep::Sixteen),
        (0x400, 32) => Ok(Deep::ThirtyTwo),
        (0x4400, 32) if surface.described.masks == [8, 0xffff_ff00, 0xff, 0] => Ok(Deep::Stenciled),
        _ => Err(unsupported(api, DdrawCase::DrawnDepthFormat)),
    }
}

/// HAL の装置が描くときに読み書きする深度の面の形。
pub(super) const fn hal_depth(surface: &Surface) -> Option<HalDepth> {
    HalDepth::of(PixelMasks { flags: surface.described.flags, four_cc: surface.described.four_cc, bits: surface.described.bits, masks: surface.described.masks })
}

/// 索引で頂点を並べ替える — 実機は範囲外の索引で落ちるので、超える索引は扱えない使い方とする。
/// `indices` はゲストの番地と 16 ビットの索引の数。無ければ頂点をそのまま返す。二つ目は索引が一度も指さない頂点。
#[flux_rs::spec(fn<T>(&mut Ctx<Ddraw>, &str, Option<(u32, u32)>, Vec<T>) -> Result<(Vec<T>, Vec<T>), End>)]
pub(super) fn remap_by_indices<T: Copy>(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, indices: Option<(u32, u32)>, verts: Vec<T>) -> Result<(Vec<T>, Vec<T>), End> {
    let Some((indices, index_count)) = indices else {
        return Ok((verts, Vec::new()));
    };
    let idx_bytes = super::super::api::read_in(ctx, api, indices, Run { count: index_count, stride: 2 }.bytes().ok_or(state("索引の大きさ"))?)?;
    let ordered = picked(&verts, &idx_bytes).ok_or(unsupported(api, DdrawCase::IndexBeyondVertices))?;
    Ok((ordered, unpicked(&verts, &idx_bytes)))
}

/// 頂点のバイト列を count 個の TLVERTEX として読む。
pub(super) fn parse_vertices(bytes: &[u8], count: u32) -> Result<Vec<Vertex>, End> {
    vertices(bytes, usize::clamped(count)).ok_or(state("頂点の読み"))
}

/// 変換済み頂点を直接使うときだけ、装置が最後のバッファを保持する。
/// XYZ は変換後の頂点を使うので、元のバッファを保持しない。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Option<u32>) -> Result<(), End>)]
fn bind_vertices(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, next: Option<u32>) -> Result<(), End> {
    let previous = device7(ctx.dll(), api, this)?.vertex_buffer;
    if previous == next {
        return Ok(());
    }
    if let Some(buffer) = next {
        retain(ctx, api, buffer)?;
    }
    device7_mut(ctx.dll_mut(), api, this)?.vertex_buffer = next;
    if let Some(buffer) = previous {
        drop_ref(ctx, buffer)?;
    }
    Ok(())
}

/// 描画を許す矩形。
pub(super) fn viewport_of([x, y, width, height, _, _]: [u32; 6]) -> Rect {
    Rect::at(Point { x, y }, Size { width, height }).absent(Absent::OutOfRange, Rect { left: 0, top: 0, right: 0, bottom: 0 })
}

/// 描く図形。
pub(super) enum Drawing {
    /// 画面の座標で渡された図形と、直接使った頂点バッファと、どの図形にも使わない頂点。
    Screen(Figures<Vertex>, Option<u32>, Vec<Vertex>),
    /// 投影する前の図形と、どの図形にも使わない頂点。
    Projected(Figures<ClipVertex>, Vec<ClipVertex>),
}

/// 図形の塗り方。
struct Style {
    /// 色を頂点の間で混ぜる (そうでなければ第一の頂点の色)。
    smooth: bool,
    /// カリング (レンダーステート 22)。
    cull: u32,
    fill: Fill,
    /// 線の終わりの画素を描く。
    last: bool,
    screen: Screen,
    /// 深度の範囲で切る。
    cut: bool,
}

/// 図形を順に面へ描く。
fn paint<T: Corner>(bytes: &mut [u8], plane: Plane, (figures, style): (Figures<T>, Style), shading: Shading, view: Rect, pipe: &mut Pipe<'_>) -> Result<(), Beyond> {
    let (Figures { points, segments, triangles }, Style { smooth, cull, fill, last, screen, cut }) = (figures, style);
    for point in points {
        if cut && !point.shown() {
            continue;
        }
        let Some(point) = point.placed(&screen) else { continue };
        rasterize_point(bytes, plane, (&point, shading), view, pipe)?;
    }
    for tips in segments {
        let tips = range::shaded(tips, smooth);
        let Some([first, second]) = (if cut { range::cut_line(tips) } else { Some(tips) }) else { continue };
        let (Some(first), Some(second)) = (first.placed(&screen), second.placed(&screen)) else { continue };
        rasterize_line(bytes, plane, ([first, second], shading), view, pipe, last)?;
    }
    for corners in triangles {
        let corners = range::shaded(corners, smooth);
        let parts = if cut { range::cut_triangle(&corners) } else { None };
        let whole = range::whole_triangle(&corners);
        let Some(sides) = parts.as_deref().absent(Absent::Declined, &whole).iter().map(|side| side.placed(&screen)).collect::<Option<Vec<Side>>>() else { continue };
        let points: Vec<[f32; 2]> = sides.iter().map(|side| side.vertex.at).collect();
        let Some(area) = twice_area(&points) else { continue };
        // 列挙の外のカリングは、ソフトウェアラスタライザではカリングしない (kikizake D3D7.STATES.OTHER)。
        let culled = match cull {
            2 => area > 0,
            3 => area < 0,
            _ => false,
        };
        // カリングは点には効かず、面積の無い三角形も点と辺は描く (kikizake D3D7.CULL)。
        if fill != Fill::Points && (culled || (fill == Fill::Solid && area == 0)) {
            continue;
        }
        rasterize_polygon(bytes, plane, (&sides, shading), view, pipe, (fill, last))?;
    }
    Ok(())
}

/// 描いた後のクリップの状態と図形の数を装置に覚える。
fn record(ddraw: &mut Ddraw, api: &'static str, this: u32, status: Status, drawn: Drawn) -> Result<(), End> {
    device7_mut(ddraw, api, this)?.clip_status = status;
    any_early_mut(ddraw, api, this)?.counts.add(drawn);
    Ok(())
}

/// Direct3D 5・6 の装置が図形を描いた後のクリップの状態と、(三角形, 線分, 点) の数。
fn follow(drawing: &Drawing, (screen, viewport): (Screen, [u32; 6]), (status, tracked): (Status, (bool, bool))) -> (Status, Drawn) {
    let [x, y, width, height, _, _] = viewport;
    let area = [x, y, width, height];
    let sizes = |triangles: usize, lines: usize, points: usize| Drawn { triangles: u32::clamped(triangles), lines: u32::clamped(lines), points: u32::clamped(points) };
    match drawing {
        // 頂点バッファの画面の座標の頂点は、切らないので状態も範囲も変えない (実機: d3d6vb.golden)。
        Drawing::Screen(_, Some(_), _) => (status, Drawn::default()),
        Drawing::Screen(figures, None, loose) => {
            let Figures { points, segments, triangles } = figures;
            let corners: Vec<[f32; 2]> = points.iter().chain(segments.iter().flatten()).chain(triangles.iter().flatten()).chain(loose).map(|vertex| vertex.at).collect();
            (after_screen(status, &corners, area, Tracked { codes: tracked.0, extents: tracked.1 }), sizes(triangles.len(), segments.len(), points.len()))
        }
        Drawing::Projected(figures, loose) => {
            let Figures { points, segments, triangles } = figures;
            let shapes: Vec<&[ClipVertex]> = points.iter().map(std::slice::from_ref).chain(segments.iter().map(<[ClipVertex; 2]>::as_slice)).chain(triangles.iter().map(<[ClipVertex; 3]>::as_slice)).collect();
            (after_projected(status, (&shapes, loose), (screen, area), tracked.1), sizes(triangles.len(), segments.len(), points.len()))
        }
    }
}

/// 縦か横が 2 のべきでないテクスチャで描いたときの答え。
const D3DERR_TEXTURE_SIZE: u32 = 0x8876_02d1;

/// 図形を描画先へ描く。DrawPrimitive と DrawIndexedPrimitive の共有の尾部。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Drawing) -> Result<Reply, End>)]
pub(super) fn render(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, drawing: Drawing) -> Result<Reply, End> {
    let process = ctx.process();
    let (ddraw, _, env) = ctx.parts();
    let dev = device7(ddraw, api, this)?;
    let surface_id = dev.surface;
    let blend = blend_of(&dev.states);
    let alpha_test = alpha_test_of(&dev.states);
    let fog = fog_of(&dev.states);
    let shading = shading_of(&dev.states);
    let smooth = dev.states.get(9) != Some(&1);
    let clipping = dev.states.get(136).is_none_or(|value| *value != 0);
    let cull = dev.states[22];
    let (view, screen) = (viewport_of(dev.viewport), if dev.early.is_some() { Screen::early(&dev.viewport) } else { Screen::of(&dev.viewport) });
    // テクスチャのステージの設定 (段 0) — 書いたもの、無ければ既定
    let tss = |index: u32| match &dev.early {
        Some(early) => early.texels.at(index),
        None => dev.texstates.iter().find(|(at, st, _)| *at == 0 && *st == index).map(|(_, _, v)| *v).absent_with(Absent::Unset, || texstate_default(Stage { stage: 0, state: index })),
    };
    // Direct3D 5 までの装置は、SetTexture の代わりに TEXTUREHANDLE (1) が面を指す。
    let bound = dev.textures.iter().find(|(at, _)| *at == 0).map(|(_, texture)| *texture);
    let tex_handle = bound.or_else(|| dev.early.as_ref().and_then(|_| dev.states.get(1).map(|handle| ddraw.handles.core_of(*handle)))).absent(Absent::Unset, 0);
    if let Ok(texture) = surface(ddraw, api, tex_handle)
        && !(texture.plane.width().is_power_of_two() && texture.plane.height().is_power_of_two())
    {
        // 実機: RGB Emulation は、縦か横が 2 のべきでないテクスチャでは何も描かない (d3d7halcopy.golden の rgb.odd)。
        return Ok(Reply::Return(D3DERR_TEXTURE_SIZE));
    }
    let image = match surface(ddraw, api, tex_handle) {
        Ok(_) if tex_handle != 0 => Some(Image::read(process, env, api, ddraw, tex_handle, (tss, &dev.states, dev.early.as_ref().map(|early| early.texels.loose())))?),
        Ok(_) | Err(_) => None,
    };
    // 深度 — 描画先に深度の面が貼り付いていて、テスト (ステート 7) が効いていれば読む
    let zbuf_id = surface(ddraw, api, surface_id)?.zbuf();
    let zenable = dev.states[7] != 0;
    let mut zband = None;
    if let Some(zbuf) = zbuf_id && let Ok(zsurface) = surface(ddraw, api, zbuf)
        && (zenable || dev.states[52] != 0 && zsurface.described.flags & DDPF_STENCILBUFFER != 0)
    {
        let format = drawn_depth(zsurface, api)?;
        if let Some(tests) = tests_of(&dev.states, format) {
            let zbounds = zsurface.plane.bounds();
            zband = read_band(process, env, api, (zbuf, zsurface), zbounds).ok().map(|band| (band, format, tests));
        }
    }
    let target = surface(ddraw, api, surface_id)?;
    let plane = target.plane;
    let bounds = plane.bounds();
    let mut band = read_band(process, env, api, (surface_id, target), bounds)?;
    let fill = fill_of(&dev.states);
    let last = dev.states.get(16).is_none_or(|value| *value != 0);
    let followed = dev.early.as_ref().map(|early| follow(&drawing, (screen, dev.viewport), (dev.clip_status, early.tracked)));
    let texture = image.as_ref().map(Image::texture);
    let mut depth = zband.as_mut().map(|(zb, format, Tests { compare, write, stencil })| Depth { format: *format, bytes: zb.bytes.as_mut_slice(), plane: zb.plane, write: *write, compare: *compare, stencil: *stencil });
    let mut pipe = Pipe { texture: texture.as_ref(), blend, alpha_test, depth: depth.as_mut(), fog };
    let style = Style { smooth, cull, fill, last, screen, cut: clipping && zenable && pipe.depth.is_some() };
    let (painted, buffer) = match drawing {
        Drawing::Screen(figures, buffer, _) => (paint(&mut band.bytes, band.plane, (figures, style), shading, view, &mut pipe), buffer),
        Drawing::Projected(figures, _) => (paint(&mut band.bytes, band.plane, (figures, Style { cut: true, ..style }), shading, view, &mut pipe), None),
    };
    painted.map_err(|Beyond| unsupported(api, DdrawCase::DrawnTooFar))?;
    write_band(ctx, &band)?;
    if let Some((zb, _, _)) = zband {
        write_band(ctx, &zb)?;
    }
    if let Some((status, drawn)) = followed {
        record(ctx.dll_mut(), api, this, status, drawn)?;
    }
    bind_vertices(ctx, api, this, buffer)?;
    Ok(Reply::Return(DD_OK))
}

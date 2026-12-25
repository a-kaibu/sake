//! 画面の固定小数点の頂点を、線分・三角形として描画先の帯へ走査する。

use sake_num::Clamped;
use crate::ddraw::cases::DdrawCase;
use super::super::api::{DD_OK, surface};
use super::super::Surface;
use super::super::refs::{drop_ref, retain};
use sake_raster::surface::plane::{Format, Plane, Rect};
use super::super::raster::{self, vertex};
use sake_raster::fixed3d::Compare;
use sake_raster::soft3d::output::{AlphaTest, Blend, Deep, Depth, Factor};
use sake_raster::soft3d::paint::{Fill, Fog, FogTable, Pipe, Shading, rasterize_line, rasterize_point, rasterize_polygon};
use sake_raster::soft3d::stage::{Address, AlphaOp, Arg, ColorOp, Texture};
use sake_raster::soft3d::vertex::Vertex;
use super::super::transfer::{read_band, write_band};
use super::figures::Figures;
use sake_raster::soft3d::{Beyond, range};
use sake_raster::soft3d::clip::{ClipVertex, Screen};
use sake_raster::soft3d::range::{Corner, Side};
use super::{device7, device7_mut};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::{Reply, state};

/// 描くときに読み書きする深度の面の形式。16 ビットと 32 ビットのほかは、描いた値を Windows と比べていない。
pub(super) fn drawn_depth(surface: &Surface, api: &'static str) -> Result<Deep, End> {
    match (surface.described.flags, surface.described.bits) {
        (0x400, 16) => Ok(Deep::Sixteen),
        (0x400, 32) => Ok(Deep::ThirtyTwo),
        _ => Err(unsupported(api, DdrawCase::DrawnDepthFormat)),
    }
}

/// 索引で頂点を並べ替える — 実機は範囲外の索引で落ちるので、超える索引は扱えない使い方とする。
/// `indices` はゲストの番地と 16 ビットの索引の数。無ければ頂点をそのまま返す。
#[flux_rs::spec(fn<T>(&mut Ctx<Ddraw>, &str, Option<(u32, u32)>, Vec<T>) -> Result<Vec<T>, End>)]
pub(super) fn remap_by_indices<T: Copy>(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, indices: Option<(u32, u32)>, verts: Vec<T>) -> Result<Vec<T>, End> {
    let Some((indices, index_count)) = indices else {
        return Ok(verts);
    };
    let idx_bytes = super::super::api::read_in(ctx, api, indices, index_count.checked_mul(2).ok_or(state("索引の大きさ"))?)?;
    let mut remapped = Vec::new();
    for pair in idx_bytes.as_chunks::<2>().0 {
        let pick = usize::from(u16::from_le_bytes(*pair));
        remapped.push(*verts.get(pick).ok_or(unsupported(api, DdrawCase::IndexBeyondVertices))?);
    }
    Ok(remapped)
}

/// 頂点のバイト列を count 個の TLVERTEX として読む。
pub(super) fn parse_vertices(bytes: &[u8], count: u32) -> Result<Vec<Vertex>, End> {
    let mut verts = Vec::new();
    for index in 0..usize::clamped(count) {
        let at = index.checked_mul(32).ok_or(state("頂点の番号"))?;
        let slice = bytes.get(at..at.checked_add(32).ok_or(state("頂点の大きさ"))?).ok_or(state("頂点の読み"))?;
        verts.push(vertex(slice).ok_or(state("頂点の読み"))?);
    }
    Ok(verts)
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
    Rect::at(x, y, width, height).unwrap_or(Rect { left: 0, top: 0, right: 0, bottom: 0 })
}

/// 描く図形。
pub(super) enum Drawing {
    /// 画面の座標で渡された図形と、直接使った頂点バッファ。
    Screen(Figures<Vertex>, Option<u32>),
    /// 投影する前の図形。
    Projected(Figures<ClipVertex>),
}

/// 多角形の符号付きの面積の二倍 (2^64 倍)。
fn area_of(sides: &[Side]) -> Option<i128> {
    let Some((hub, rest)) = sides.split_first() else { return Some(0) };
    let ([x, y], mut area) = (hub.vertex.at, 0i128);
    let away = |to: f32, from: f32| raster::fixed(to.to_bits())?.checked_sub(raster::fixed(from.to_bits())?);
    for [from, to] in rest.array_windows::<2>() {
        let ([x0, y0], [x1, y1]) = (from.vertex.at, to.vertex.at);
        let turned = away(x0, x)?.checked_mul(away(y1, y)?)?.checked_sub(away(x1, x)?.checked_mul(away(y0, y)?)?)?;
        area = area.checked_add(turned)?;
    }
    Some(area)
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
        let Some(sides) = parts.as_deref().unwrap_or(&whole).iter().map(|side| side.placed(&screen)).collect::<Option<Vec<Side>>>() else { continue };
        let Some(area) = area_of(&sides) else { continue };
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

/// 描画先との混ぜ。レンダーステート 27 (有効か)・19 (元の因子)・20 (描画先の因子)。
///
/// BOTHSRCALPHA (12)・BOTHINVSRCALPHA (13) を元に据えると描画先の因子は据えた値に関わらず連動する (実機: d3d7blend.golden の bothsrc)。
/// 列挙の外の因子は既定 (元は ONE、描画先は ZERO) になる (kikizake D3D7.STATES.OTHER)。
fn blend_of(states: &[u32]) -> Option<Blend> {
    let state = |index: usize| states.get(index).copied();
    if state(27).is_none_or(|enabled| enabled == 0) {
        return None;
    }
    let factor = |code: Option<u32>, fallback: Factor| match code.and_then(Factor::of) {
        Some(factor) => factor,
        None => fallback,
    };
    Some(match state(19) {
        Some(12) => Blend { source: Factor::SourceAlpha, target: Factor::InverseSourceAlpha },
        Some(13) => Blend { source: Factor::InverseSourceAlpha, target: Factor::SourceAlpha },
        source => Blend { source: factor(source, Factor::One), target: factor(state(20), Factor::Zero) },
    })
}

/// アルファテスト。レンダーステート 15 (有効か)・25 (比較)・24 (参照)。比較が列挙の外なら試さない。
fn alpha_test_of(states: &[u32]) -> Option<AlphaTest> {
    let state = |index: usize| states.get(index).copied();
    if state(15).is_none_or(|enabled| enabled == 0) {
        return None;
    }
    let compare = Compare::of(state(25)?)?;
    Some(AlphaTest { compare, reference: state(24).unwrap_or(0) })
}

/// 霧。レンダーステート 28 (有効か)・35 (表の様式)・34 (色)・36 (始め)・37 (終わり)・38 (濃さ)。
fn fog_of(states: &[u32]) -> Option<Fog> {
    let state = |index: usize, fallback: u32| states.get(index).map_or(fallback, |value| *value);
    if state(28, 0) == 0 {
        return None;
    }
    let single = |index: usize, fallback: f32| f32::from_bits(state(index, fallback.to_bits()));
    let table = match state(35, 0) {
        0 => FogTable::Vertex,
        1 => FogTable::Exponential { density: single(38, 1.0) },
        2 => FogTable::Squared { density: single(38, 1.0) },
        3 => FogTable::Linear { start: single(36, 0.0), end: single(37, 1.0) },
        _ => FogTable::Clear,
    };
    Some(Fog { table, color: state(34, 0) })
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
    let shading = Shading { dither: dev.states.get(26).is_some_and(|value| *value != 0), specular: dev.states.get(29).is_some_and(|value| *value != 0) };
    let smooth = dev.states.get(9) != Some(&1);
    let clipping = dev.states.get(136).is_none_or(|value| *value != 0);
    let cull = dev.states.get(22).copied().unwrap_or(3);
    let (view, screen) = (viewport_of(dev.viewport), Screen::of(&dev.viewport));
    // テクスチャのステージの設定 (段 0) — 書いたもの、無ければ既定
    let tss = |index: u32| dev.texstates.iter().find(|(at, st, _)| *at == 0 && *st == index).map_or_else(|| super::super::texstate_default(0, index), |(_, _, v)| *v);
    let color_stage = (ColorOp::of(tss(1)), Arg::of(tss(2)), Arg::of(tss(3)));
    let alpha_stage = (AlphaOp::of(tss(4)), Arg::of(tss(5)), Arg::of(tss(6)));
    let address = (Address::of(tss(13)), Address::of(tss(14)));
    let linear = tss(16) == 2;
    let tex_handle = dev.textures.iter().find(|(at, _)| *at == 0).map_or(0, |(_, h)| *h);
    if let Ok(texture) = surface(ddraw, api, tex_handle)
        && !(texture.plane.width().is_power_of_two() && texture.plane.height().is_power_of_two())
    {
        // 実機: RGB Emulation は、縦か横が 2 のべきでないテクスチャでは何も描かない (d3d7halcopy.golden の rgb.odd)。
        return Ok(Reply::Return(D3DERR_TEXTURE_SIZE));
    }
    let key_enabled = dev.states.get(41).copied().unwrap_or(0) != 0;
    let mut tex_band = None;
    if tex_handle != 0
        && let Ok(texsurf) = surface(ddraw, api, tex_handle)
        && texsurf.format() != Format::Indexed8
    {
        if texsurf.format().masks().is_none() {
            return Err(unsupported(api, DdrawCase::DrawnTextureFormat));
        }
        // 実機: COLORKEYENABLE (41) が立っていて面にキーがあれば、合うテクセルは透ける (d3d7ckey.golden)
        let key = if key_enabled { texsurf.key.map(|low| texsurf.format().keyed(low)) } else { None };
        tex_band = read_band(process, env, api, texsurf, texsurf.plane.bounds()).ok().map(|texband| (texband, texsurf.plane, texsurf.format(), key));
    }
    // 深度 — 描画先に深度の面が貼り付いていて、テスト (ステート 7) が効いていれば読む
    let zbuf_id = surface(ddraw, api, surface_id)?.zbuf();
    let zenable = dev.states.get(7).copied().unwrap_or(0) != 0;
    let zwrite = dev.states.get(14).copied().unwrap_or(1) != 0;
    let zfunc = match dev.states.get(23).copied().and_then(Compare::of) {
        Some(compare) => compare,
        // 列挙の外の比較は既定の LESSEQUAL (kikizake D3D7.STATES.OTHER)。
        None => Compare::LessEqual,
    };
    let mut zband = None;
    if zenable && let Some(zbuf) = zbuf_id && let Ok(zsurface) = surface(ddraw, api, zbuf) {
        let format = drawn_depth(zsurface, api)?;
        let zbounds = zsurface.plane.bounds();
        zband = read_band(process, env, api, zsurface, zbounds).ok().map(|band| (band, format));
    }
    let target = surface(ddraw, api, surface_id)?;
    let plane = target.plane;
    let bounds = plane.bounds();
    let mut band = read_band(process, env, api, target, bounds)?;
    let fill = match dev.states.get(8) {
        Some(1) => Fill::Points,
        Some(2) => Fill::Edges,
        _ => Fill::Solid,
    };
    let last = dev.states.get(16).is_none_or(|value| *value != 0);
    let texture = tex_band.as_ref().map(|(texband, texplane, texformat, key)| Texture {
        bytes: texband.bytes.as_slice(),
        plane: *texplane,
        format: *texformat,
        color: color_stage,
        alpha: alpha_stage,
        address,
        linear,
        key: *key,
    });
    let mut depth = zband.as_mut().map(|(zb, format)| Depth { format: *format, bytes: zb.bytes.as_mut_slice(), plane: zb.plane, write: zwrite, compare: zfunc });
    let mut pipe = Pipe { texture: texture.as_ref(), blend, alpha_test, depth: depth.as_mut(), fog };
    let style = Style { smooth, cull, fill, last, screen, cut: clipping && pipe.depth.is_some() };
    let (painted, buffer) = match drawing {
        Drawing::Screen(figures, buffer) => (paint(&mut band.bytes, band.plane, (figures, style), shading, view, &mut pipe), buffer),
        Drawing::Projected(figures) => (paint(&mut band.bytes, band.plane, (figures, Style { cut: true, ..style }), shading, view, &mut pipe), None),
    };
    painted.map_err(|Beyond| unsupported(api, DdrawCase::DrawnTooFar))?;
    write_band(ctx, &band)?;
    if let Some((zb, _)) = zband {
        write_band(ctx, &zb)?;
    }
    bind_vertices(ctx, api, this, buffer)?;
    Ok(Reply::Return(DD_OK))
}

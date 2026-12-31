//! 画面の固定小数点の頂点を、線分・三角形として描画先の帯へ走査する。

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_raster::soft3d::clip::{ClipVertex, Screen};
use sake_raster::soft3d::output::Depth;
use sake_raster::soft3d::paint::Pipe;
use sake_raster::soft3d::vertex::Vertex;
use sake_raster::soft3d::Beyond;
use sake_winapi::args::ComObject;
use sake_winapi::step::Halt;

use super::depths::drawn_depth;
use super::image::Image;
use super::Shown;
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::DD_OK;
use crate::creation::DDPF_STENCILBUFFER;
use crate::depth::{Tests, tests_of};
use crate::figures::Figures;
use crate::states::{alpha_test_of, blend_of, fill_of, fog_of, shading_of};
use crate::texels::{Stage, texstate_default};
use crate::tracking::{Drawn, Status, Tracked, after_projected, after_screen};
use crate::transfer::band;

mod paint;
use paint::{Style, paint};

/// 縦か横が 2 のべきでないテクスチャで描いたときの答え。
const D3DERR_TEXTURE_SIZE: u32 = 0x8876_02d1;

/// 描く図形。
pub enum Drawing {
    /// 画面の座標で渡された図形と、直接使った頂点バッファと、どの図形にも使わない頂点。
    Screen(Figures<Vertex>, Option<u32>, Vec<Vertex>),
    /// 投影する前の図形と、どの図形にも使わない頂点。
    Projected(Figures<ClipVertex>, Vec<ClipVertex>),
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

/// 変換済み頂点を直接使うときだけ、装置が最後のバッファを保持する。
/// XYZ は変換後の頂点を使うので、元のバッファを保持しない。
fn bind_vertices(state: &mut Surfaces<'_>, this: u32, next: Option<u32>, shown: &mut Shown) -> Result<(), Halt> {
    let previous = state.table.device7(this)?.vertex_buffer;
    if previous == next {
        return Ok(());
    }
    if let Some(buffer) = next {
        state.table.retain(ComObject(buffer), 1)?;
    }
    state.table.device7_mut(this)?.vertex_buffer = next;
    if let Some(buffer) = previous {
        state.table.release(ComObject(buffer), 1, &mut shown.free)?;
    }
    Ok(())
}

/// 描いた後のクリップの状態と図形の数を装置に覚える。
fn record(state: &mut Surfaces<'_>, this: u32, status: Status, drawn: Drawn) -> Result<(), Halt> {
    state.table.device7_mut(this)?.clip_status = status;
    state.table.early_mut(this)?.counts.add(drawn);
    Ok(())
}

/// 図形を描画先へ描く。DrawPrimitive と DrawIndexedPrimitive の共有の尾部。
///
/// # Errors
///
/// 装置でないか、描いた値を Windows と比べていない形式の面やテクスチャは扱わない使い方。
pub fn render(state: &mut Surfaces<'_>, this: u32, drawing: Drawing, shown: &mut Shown) -> Result<u32, Halt> {
    let Surfaces { table, guest } = state;
    let dev = table.device7(this)?;
    let surface_id = dev.surface;
    let blend = blend_of(&dev.states);
    let alpha_test = alpha_test_of(&dev.states);
    let fog = fog_of(&dev.states);
    let shading = shading_of(&dev.states);
    let smooth = dev.states.get(9) != Some(&1);
    let clipping = dev.states.get(136).is_none_or(|value| *value != 0);
    let cull = dev.states[22];
    let (view, screen) = (dev.view_rect(), if dev.early.is_some() { Screen::early(&dev.viewport) } else { Screen::of(&dev.viewport) });
    // テクスチャのステージの設定 (段 0) — 書いたもの、無ければ既定
    let tss = |index: u32| match &dev.early {
        Some(early) => early.texels.at(index),
        None => dev.texstates.iter().find(|(at, st, _)| *at == 0 && *st == index).map(|(_, _, v)| *v).absent_with(Absent::Unset, || texstate_default(Stage { stage: 0, state: index })),
    };
    // Direct3D 5 までの装置は、SetTexture の代わりに TEXTUREHANDLE (1) が面を指す。
    let bound = dev.textures.iter().find(|(at, _)| *at == 0).map(|(_, texture)| *texture);
    let tex_handle = bound.or_else(|| dev.early.as_ref().and_then(|_| dev.states.get(1).map(|handle| table.handles.core_of(*handle)))).absent(Absent::Unset, 0);
    if let Ok(texture) = table.surface(tex_handle)
        && !(texture.plane.width().is_power_of_two() && texture.plane.height().is_power_of_two())
    {
        // 実機: RGB Emulation は、縦か横が 2 のべきでないテクスチャでは何も描かない (d3d7halcopy.golden の rgb.odd)。
        return Ok(D3DERR_TEXTURE_SIZE);
    }
    let image = match table.surface(tex_handle) {
        Ok(_) if tex_handle != 0 => Some(Image::read(table, guest, tex_handle, (tss, &dev.states, dev.early.as_ref().map(|early| early.texels.loose())))?),
        Ok(_) | Err(_) => None,
    };
    // 深度 — 描画先に深度の面が貼り付いていて、テスト (ステート 7) が効いていれば読む
    let zbuf_id = table.surface(surface_id)?.zbuf();
    let zenable = dev.states[7] != 0;
    let mut zband = None;
    if let Some(zbuf) = zbuf_id && let Ok(zsurface) = table.surface(zbuf)
        && (zenable || dev.states[52] != 0 && zsurface.described.flags & DDPF_STENCILBUFFER != 0)
    {
        let format = drawn_depth(zsurface)?;
        if let Some(tests) = tests_of(&dev.states, format) {
            let zbounds = zsurface.plane.bounds();
            zband = match band::read_from(table, guest, zbuf, zbounds) {
                Ok(read) => Some((read, format, tests)),
                Err(_) => None,
            };
        }
    }
    let target = table.surface(surface_id)?;
    let plane = target.plane;
    let bounds = plane.bounds();
    let mut drawn_band = band::read_from(table, guest, surface_id, bounds)?;
    let fill = fill_of(&dev.states);
    let last = dev.states.get(16).is_none_or(|value| *value != 0);
    let followed = dev.early.as_ref().map(|early| follow(&drawing, (screen, dev.viewport), (dev.clip_status, early.tracked)));
    let texture = image.as_ref().map(Image::texture);
    let mut depth = zband.as_mut().map(|(zb, format, Tests { compare, write, stencil })| Depth { format: *format, bytes: zb.bytes.as_mut_slice(), plane: zb.plane, write: *write, compare: *compare, stencil: *stencil });
    let mut pipe = Pipe { texture: texture.as_ref(), blend, alpha_test, depth: depth.as_mut(), fog };
    let style = Style { smooth, cull, fill, last, screen, cut: clipping && zenable && pipe.depth.is_some() };
    let (painted, buffer) = match drawing {
        Drawing::Screen(figures, buffer, _) => (paint(&mut drawn_band.bytes, drawn_band.plane, (figures, style), shading, view, &mut pipe), buffer),
        Drawing::Projected(figures, _) => (paint(&mut drawn_band.bytes, drawn_band.plane, (figures, Style { cut: true, ..style }), shading, view, &mut pipe), None),
    };
    painted.map_err(|Beyond| Halt::Refused(DdrawCase::DrawnTooFar.into()))?;
    shown.write(state, &drawn_band)?;
    if let Some((zb, _, _)) = zband {
        shown.write(state, &zb)?;
    }
    if let Some((status, drawn)) = followed {
        record(state, this, status, drawn)?;
    }
    bind_vertices(state, this, buffer, shown)?;
    Ok(DD_OK)
}

#[cfg(test)]
mod tests;

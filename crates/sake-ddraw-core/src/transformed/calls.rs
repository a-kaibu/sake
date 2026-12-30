//! IDirect3DViewport・2・3::TransformVertices と LightElements (guest/d3d6part.golden)。

use sake_raster::fixed3d::mat_mul;
use sake_raster::soft3d::clip::Screen;
use sake_winapi::args::{ComObject, DataLength, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Clipping, Codes, Depth, depth_of, extent, through};
use crate::borrow::Surfaces;
use crate::buffers::Row;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, E_INVALIDARG, E_NOTIMPL};
use crate::device7::broken;
use crate::tracking::codes_of;
use crate::view::edges;

/// D3DTRANSFORMDATA の大きさ。
const DATA_BYTES: u32 = 52;

/// 源と行き先の `index` 番目の番地。
fn element(row: Row, index: u32) -> Result<Va, Halt> {
    row.at(index).map(Va::new).ok_or(broken("頂点の番地"))
}

/// `at` から `bytes` バイト先の番地。
fn after(at: Va, bytes: u32) -> Result<Va, Halt> {
    at.checked_add(bytes).ok_or(broken("頂点の番地"))
}

/// 扱わない使い方。
fn refused(case: DdrawCase) -> Halt {
    Halt::Refused(case.into())
}

/// IDirect3DViewport2・3::TransformVertices。
///
/// 装置に付けていないビューポートは実機が落ちる。
///
/// # Errors
///
/// ビューポートでないか、装置に付けていないか、深さの定まらない頂点か、読み書きできない引数なら扱わない使い方。
pub fn transform_vertices(mut state: Surfaces<'_>, (this, count, data, flags, offscreen): (ComObject, DataLength, Va, Flags, Va)) -> Result<Answer, Halt> {
    // D3DTRANSFORMDATA の語: 大きさ、源と歩幅、行き先と歩幅、同次の座標、切り取りの語、その積と和、矩形。
    let [size, source, source_stride, out, out_stride, homogeneous, _, _, _, left, top, right, bottom]: [u32; 13] = state.words(data)?;
    let Some(clipping) = Clipping::of_flags(flags.0).filter(|_| size == DATA_BYTES) else { return Ok(Answer::new(E_INVALIDARG)) };
    let found = state.table.viewport(this.0)?;
    let (Some(device), Some(window)) = (found.device, found.window) else { return Err(refused(DdrawCase::ViewportWithoutDevice)) };
    let [_, world, view, projection, ..] = state.table.any_device7(device)?.transforms;
    let projected = mat_mul(&mat_mul(&world, &view), &projection);
    let boxed = mat_mul(&projected, &window.unit().map(f32::to_bits));
    let [x, y, width, height] = window.area;
    let screen = Screen::early(&[x, y, width, height, 0, 0x3f80_0000]);
    let mut gathered = Codes::NONE;
    let mut points = Vec::new();
    for index in 0..count.0 {
        // D3DLVERTEX の 8 語。
        let [px, py, pz, _, color, specular, tu, tv]: [u32; 8] = state.words(element(Row { base: source, stride: source_stride }, index)?)?;
        let point = [px, py, pz].map(f32::from_bits);
        let at = through(point, &boxed.map(f32::from_bits));
        let codes = codes_of(at);
        gathered = gathered.with(codes);
        let Some(Depth { rhw, z }) = depth_of(at) else { return Err(refused(DdrawCase::VertexWithoutDepth)) };
        let [ux, uy, _, _] = at;
        let to = element(Row { base: out, stride: out_stride }, index)?;
        if clipping == Clipping::Unclipped || codes == 0 {
            let [sx, sy] = screen.placed([ux, uy], rhw);
            points.push([sx, sy]);
            state.put_words(to, &[sx.to_bits(), sy.to_bits(), z.to_bits()])?;
        }
        state.put_words(after(to, 12)?, &[rhw.to_bits(), color, specular, tu, tv])?;
        if clipping == Clipping::Clipped {
            let [hx, hy, hz, _] = through(point, &projected.map(f32::from_bits));
            state.put_words(element(Row { base: homogeneous, stride: 16 }, index)?, &[codes, hx.to_bits(), hy.to_bits(), hz.to_bits()])?;
        }
    }
    // 切り取るときだけ、切り取りの積と和を返す。
    let off = if clipping == Clipping::Clipped {
        state.put_words(after(data, 28)?, &[gathered.all, gathered.any])?;
        gathered.all
    } else {
        0
    };
    let before = [left, top, right, bottom].map(|word| i32::from_le_bytes(word.to_le_bytes()));
    let grown = extent(before, &points, edges(window.area));
    state.put_words(after(data, 36)?, &grown.map(|edge| u32::from_le_bytes(edge.to_le_bytes())))?;
    if offscreen.get() != 0 {
        state.put_words(offscreen, &[off])?;
    }
    Ok(Answer::new(DD_OK))
}

/// IDirect3DViewport・2・3::LightElements。実機は E_NOTIMPL。
///
/// # Errors
///
/// 無い。
pub const fn light_elements(_: Surfaces<'_>, _: (ComObject, DataLength, Va)) -> Result<Answer, Halt> {
    Ok(Answer::new(E_NOTIMPL))
}

#[cfg(test)]
mod tests;

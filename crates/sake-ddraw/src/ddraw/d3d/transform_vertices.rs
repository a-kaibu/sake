//! IDirect3DViewport・2・3::TransformVertices と LightElements (guest/d3d6part.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength, Flags};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_ddraw_core::tracking::codes_of;
use sake_ddraw_core::transformed::{Clipping, extent, through};
use sake_raster::fixed3d::mat_mul;
use sake_raster::soft3d::clip::Screen;

use super::view::viewport;
use super::xyz::read_transforms;
use super::{E_INVALIDARG, any_device7};
use crate::ddraw::Ddraw;
use crate::ddraw::api::{DD_OK, read_in, read_words, write_out, write_words};
use crate::ddraw::cases::DdrawCase;

/// D3DTRANSFORMDATA の大きさ。
const DATA_BYTES: u32 = 52;
/// D3DLVERTEX の大きさ。
const LIT_BYTES: u32 = 32;
/// E_NOTIMPL。
const E_NOTIMPL: u32 = 0x8000_4001;

/// D3DTRANSFORMDATA の語: 大きさ、源と歩幅、行き先と歩幅、同次の座標、切り取りの語、その積と和、矩形。
type Data = [u32; 13];

/// 源と行き先の `index` 番目の番地。
fn element(base: u32, stride: u32, index: u32) -> Result<u32, End> {
    index.checked_mul(stride).and_then(|offset| base.checked_add(offset)).ok_or(state("頂点の番地"))
}

/// IDirect3DViewport2・3::TransformVertices。
///
/// 装置に付けていないビューポートは実機が落ちる。
pub(in crate::ddraw) fn transform_vertices(ctx: &mut Ctx<'_, '_, Ddraw>, (this, count, data, flags, offscreen): (ComObject, DataLength, Va, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::TransformVertices";
    let given: Data = read_words(ctx, API, data.get())?;
    let [size, source, source_stride, out, out_stride, homogeneous, _, _, _, left, top, right, bottom] = given;
    let Some(clipping) = Clipping::of_flags(flags.0).filter(|_| size == DATA_BYTES) else { return Ok(Reply::Return(E_INVALIDARG)) };
    let found = viewport(ctx.dll(), API, this.0)?;
    let (Some(device), Some(window)) = (found.device, found.window) else { return Err(unsupported(API, DdrawCase::ViewportWithoutDevice)) };
    let (world, view, projection) = read_transforms(any_device7(ctx.dll(), API, device)?);
    let projected = mat_mul(&mat_mul(&world, &view), &projection);
    let boxed = mat_mul(&projected, &window.unit().map(f32::to_bits));
    let [x, y, width, height] = window.area;
    let screen = Screen::early(&[x, y, width, height, 0, 0x3f80_0000]);
    let (mut all, mut any) = (!0u32, 0u32);
    let mut points = Vec::new();
    for index in 0..count.0 {
        let bytes = read_in(ctx, API, element(source, source_stride, index)?, LIT_BYTES)?;
        let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        let &[px, py, pz, _, color, specular, tu, tv] = words.as_slice() else { return Err(state("頂点の読み")) };
        let point = [px, py, pz].map(f32::from_bits);
        let at = through(point, &boxed.map(f32::from_bits));
        let codes = codes_of(at);
        all &= codes;
        any |= codes;
        let [ux, uy, uz, w] = at;
        if !w.is_finite() || w == 0.0 {
            return Err(unsupported(API, DdrawCase::VertexWithoutDepth));
        }
        let rhw = 1.0 / w;
        let shown = clipping == Clipping::Unclipped || codes == 0;
        let to = element(out, out_stride, index)?;
        if shown {
            let [sx, sy] = screen.placed([ux, uy], rhw);
            points.push([sx, sy]);
            write_words(ctx, API, to, &[sx.to_bits(), sy.to_bits(), (uz * rhw).to_bits()])?;
        }
        write_words(ctx, API, to.wrapping_add(12), &[rhw.to_bits(), color, specular, tu, tv])?;
        if clipping == Clipping::Clipped {
            let [hx, hy, hz, _] = through(point, &projected.map(f32::from_bits));
            write_words(ctx, API, element(homogeneous, 16, index)?, &[codes, hx.to_bits(), hy.to_bits(), hz.to_bits()])?;
        }
    }
    // 切り取るときだけ、切り取りの積と和を返す。
    let off = if clipping == Clipping::Clipped {
        write_words(ctx, API, data.get().wrapping_add(28), &[all, any])?;
        all
    } else {
        0
    };
    let visible = (
        i32::from_le_bytes(x.to_le_bytes()),
        i32::from_le_bytes(y.to_le_bytes()),
        i32::from_le_bytes(x.saturating_add(width).to_le_bytes()),
        i32::from_le_bytes(y.saturating_add(height).to_le_bytes()),
    );
    let before = [left, top, right, bottom].map(|word| i32::from_le_bytes(word.to_le_bytes()));
    let grown = extent(before, &points, visible);
    write_words(ctx, API, data.get().wrapping_add(36), &grown.map(|edge| u32::from_le_bytes(edge.to_le_bytes())))?;
    if offscreen.get() != 0 {
        write_out(ctx, API, offscreen.get(), &off.to_le_bytes())?;
    }
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DViewport・2・3::LightElements。実機は E_NOTIMPL。
pub(in crate::ddraw) const fn light_elements(_ctx: &mut Ctx<'_, '_, Ddraw>, _args: (ComObject, DataLength, Va)) -> Result<Reply, End> {
    Ok(Reply::Return(E_NOTIMPL))
}

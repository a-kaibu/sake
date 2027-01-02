//! HAL の装置の、画面座標の頂点の描画。
//!
//! 状態を描画の手順に直す計算は [`crate::hal`] にあり、ここは面と頂点を読み、描いた画素を書き戻す。
//! 実機 (guest/d3d7haltri.golden・d3d7halcopy.golden)。

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_raster::fixed3d::lines::{Lines, narrow, turned, unturned, widened};
use sake_raster::fixed3d::{Depths, Layout, Shape, Target, fvf_stride};
use sake_raster::surface::plane::Format;
use sake_winapi::step::Halt;

use super::Shown;
use super::arrays::read_run;
use super::depths::hal_depth;
use super::meshed::Meshed;
use crate::borrow::Surfaces;
use crate::buffers::Run;
use crate::cases::DdrawCase;
use crate::codes::DD_OK;
use crate::creation::{DDPF_STENCILBUFFER, DDSCAPS_LOCALVIDMEM, DDSCAPS_MIPMAP, DDSCAPS_TEXTURE};
use crate::depth::HalDepth;
use crate::device7::broken;
use crate::devices::Rasterizer;
use crate::hal::early::seen as early_seen;
use crate::hal::space::{Rig, space};
use crate::hal::{PixelMasks, Picture, Scene, color_key, is_measured_format, is_whole, pipeline, texture_format};
use crate::surface::Surface;
use crate::transfer::band::{self, Band};

fn refused() -> Halt {
    Halt::Refused(DdrawCase::HardwareDevice.into())
}

/// DDPF_ALPHA と DDPF_LUMINANCE。
const LATE_FORMATS: u32 = 0x2 | 0x2_0000;

/// 描ける面か: ビデオメモリにあって、Lock も GetDC もしていない。
const fn usable(surface: &Surface) -> bool {
    surface.is(DDSCAPS_LOCALVIDMEM) && surface.locks.is_empty() && surface.dc.is_none()
}

/// 面の全体の帯。
fn whole_band(state: &mut Surfaces<'_>, id: u32) -> Result<Band, Halt> {
    let bounds = state.table.surface(id)?.plane.bounds();
    band::read(state, id, bounds)
}

/// HAL の装置で、画面座標の頂点を描く。
///
/// 覆った画素が描かれ、深度の比べと書き込みをする設定なら深度の面も変わる。シーンの外でも描く。旗は使わない。
pub(super) fn draw(state: &mut Surfaces<'_>, args: Meshed, shown: &mut Shown) -> Result<u32, Halt> {
    let Meshed { this, kind, fvf, vertices, count, flags: _, indices } = args;
    let dev = state.table.any_device7(this)?;
    let shape = Shape::of(kind).ok_or_else(refused)?;
    let drawn = indices.map(|indices| indices.count).absent(Absent::Omitted, count);
    if dev.rasterizer != Rasterizer::Hal || !is_measured_format(fvf) || !is_whole(shape, drawn) {
        return Err(refused());
    }
    let (dev_states, viewport, target) = (dev.states, dev.viewport, dev.surface);
    // Direct3D 5 までの装置は、SetTexture の代わりに TEXTUREHANDLE (1) が面を指す。
    let handle = dev.early.as_ref().and_then(|_| dev.states.get(1).copied()).filter(|handle| *handle != 0);
    let bound = match dev.textures[..] {
        [] => handle.map(|handle| state.table.handles.core_of(handle)),
        [(0, texture)] => Some(texture),
        _ => return Err(refused()),
    };
    if bound == Some(target) {
        return Err(refused());
    }
    let onto = state.table.surface(target)?;
    if !usable(onto) || onto.format() != Format::Rgb32 {
        return Err(refused());
    }
    let (plane, zbuffer) = (onto.plane, onto.zbuf());
    let width = u16::try_from(plane.width()).map_err(|_| refused())?;
    let height = u16::try_from(plane.height()).map_err(|_| refused())?;
    // 深度のテストもステンシルも切れていれば、深度の面に触れない。
    let zbuffer = match zbuffer {
        Some(id) => {
            let depth = state.table.surface(id)?;
            let tested = dev_states.get(7) != Some(&0) || dev_states.get(52) != Some(&0) && depth.described.flags & DDPF_STENCILBUFFER != 0;
            match tested.then(|| hal_depth(depth).ok_or_else(refused)).transpose()? {
                Some(form) if usable(depth) && (depth.plane.width(), depth.plane.height()) == (plane.width(), plane.height()) => Some((id, form)),
                Some(_) => return Err(refused()),
                None => None,
            }
        }
        None => None,
    };
    let held = match bound {
        Some(texture) => {
            let early = state.table.any_device7(this)?.early.is_some();
            let source = state.table.surface(texture)?;
            let mipped = source.is(DDSCAPS_MIPMAP);
            if !source.is(DDSCAPS_TEXTURE) || !usable(source) {
                return Err(refused());
            }
            let described = source.described;
            // 明るさ・アルファだけの形式は、IDirect3DDevice7 でだけ測った (d3d7halfmt.golden)。
            if early && described.flags & LATE_FORMATS != 0 {
                return Err(refused());
            }
            let format = texture_format(PixelMasks { flags: described.flags, four_cc: described.four_cc, bits: described.bits, masks: described.masks }).ok_or_else(refused)?;
            let size = (u16::try_from(source.plane.width()).map_err(|_| refused())?, u16::try_from(source.plane.height()).map_err(|_| refused())?);
            // カラーキーは IDirect3DDevice7 の、下の段の無い RGB のテクスチャでだけ測った (d3d7halkey.golden)。
            let key = match source.key {
                Some(low) if !early && !mipped => Some(color_key(PixelMasks { flags: described.flags, four_cc: described.four_cc, bits: described.bits, masks: described.masks }, low).ok_or_else(refused)?),
                Some(_) => return Err(refused()),
                None => None,
            };
            Some((whole_band(state, texture)?, size, format, mipped, key))
        }
        None => None,
    };
    let dev = state.table.any_device7(this)?;
    let (states, stages) = match &dev.early {
        Some(early) => {
            // 透明さのある形式は DDPF_ALPHAPIXELS か FourCC を持つ。
            let opaque = match bound {
                Some(texture) => state.table.surface(texture)?.described.flags & 5 == 0,
                None => false,
            };
            let seen = early_seen(&dev.states, &dev.texstates, (early.edition, &early.texels, opaque));
            (seen.states, seen.stages)
        }
        None => (dev.states.to_vec(), dev.texstates.clone()),
    };
    let mut depth_band = match zbuffer {
        Some((id, form)) => Some((whole_band(state, id)?, form)),
        None => None,
    };
    let mut depths = depth_band.as_ref().map(|(band, form)| {
        let lines = Lines { pitch: usize::clamped(band.plane.pitch()), width: usize::clamped(plane.width()) };
        match form {
            HalDepth::Sixteen => widened(&band.bytes, lines),
            HalDepth::Packed { .. } => turned(&band.bytes, lines),
        }
    });
    let stride = fvf_stride(fvf);
    let bytes = read_run(state, vertices, Run { count, stride })?;
    let order: Vec<usize> = match indices {
        Some(indices) => {
            let words = read_run(state, indices.at, Run { count: indices.count, stride: 2 })?;
            words.as_chunks::<2>().0.iter().map(|two| usize::from(u16::from_le_bytes(*two))).collect()
        }
        None => (0..usize::clamped(count)).collect(),
    };
    let mut band = whole_band(state, target)?;
    let picture = held.as_ref().map(|(texels, (width, height), format, _, key)| Picture { width: *width, height: *height, pitch: usize::clamped(texels.plane.pitch()), texels: &texels.bytes, format: *format, key: *key });
    let scene = Scene { states: &states, stages: &stages, viewport, depth: zbuffer.map(|(_, form)| form), texture: picture };
    // ミップの段のあるテクスチャは、段を選ばない設定 (D3DTFP_NONE) だけを測った。
    if held.as_ref().is_some_and(|(_, _, _, mipped, _)| *mipped && scene.word(18) != 1) {
        return Err(refused());
    }
    let mut made = pipeline(&scene).ok_or_else(refused)?;
    let layout = Layout::of(fvf).ok_or_else(refused)?;
    if fvf & 0x0e == 0x02 {
        // 実機: 視点を固定した反射 (LOCALVIEWER が 0) は、Direct3D 8 の計算と大きく違う。
        if states.get(137) != Some(&0) && states.get(29) != Some(&0) && states.get(142) == Some(&0) {
            return Err(refused());
        }
        let dev = state.table.any_device7(this)?;
        let rig = Rig { transforms: &dev.transforms, material: &dev.material, lamps: &dev.lights };
        let placed = space(&states, rig, layout).ok_or_else(refused)?;
        // 表の霧は、射影が w を残すなら、奥行の代わりに w で決める (Direct3D 8 と同じ)。
        let [.., z, _, _, _, w] = placed.projection;
        if let Some(fog) = made.output.fog.as_mut() {
            fog.far = z != 0.0 || w != 1.0;
        }
        made.space = placed;
    } else if states.get(35) != Some(&0) {
        return Err(refused());
    }
    let corners: Vec<&[u8]> = bytes.chunks_exact(usize::clamped(stride).max(1)).collect();
    let mut onto = Target {
        width,
        height,
        pitch: usize::clamped(band.plane.pitch()),
        format: sake_raster::fixed3d::Format::of(22).ok_or(broken("描画先の形式"))?,
        pixels: &mut band.bytes,
        depths: depths.as_mut().zip(zbuffer).map(|(pixels, (_, form))| Depths { grain: form.grain(), pitch: usize::clamped(plane.width()), pixels, stops_at_far: true }),
    };
    if made.draw(&mut onto, layout, shape, (&corners, &order)) != Some(true) {
        return Err(refused());
    }
    shown.write(state, &band)?;
    if let (Some((band, form)), Some(depths)) = (depth_band.as_mut(), depths) {
        let lines = Lines { pitch: usize::clamped(band.plane.pitch()), width: usize::clamped(plane.width()) };
        match form {
            HalDepth::Sixteen => narrow(&depths, &mut band.bytes, lines),
            HalDepth::Packed { .. } => unturned(&depths, &mut band.bytes, lines),
        }
        shown.write(state, band)?;
    }
    Ok(DD_OK)
}

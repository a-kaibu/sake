//! HAL の装置の、画面座標の頂点の DrawPrimitive。
//!
//! 状態を描画の手順に直す計算は [`sake_ddraw_core::hal`] にあり、ここは面と頂点を読み、描いた画素を書き戻す。
//! 実機 (guest/d3d7haltri.golden・d3d7halcopy.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_ddraw_core::buffers::Run;
use sake_ddraw_core::hal::{PixelMasks, Picture, Scene, is_measured_format, is_whole, pipeline, texture_format};
use sake_raster::fixed3d::lines::{Lines, narrow, turned, unturned, widened};
use sake_raster::fixed3d::{Depths, Layout, Shape, Target, fvf_stride};
use sake_raster::surface::plane::Format;
use super::super::api::{DD_OK, read_in, surface};
use super::super::transfer::{Band, read_surface_band, write_band};
use super::super::{DDSCAPS_LOCALVIDMEM, DDSCAPS_TEXTURE, Rasterizer, Surface};
use super::any_device7;
use sake_ddraw_core::draw::depths::hal_depth;
use sake_ddraw_core::creation::DDSCAPS_MIPMAP;
use sake_ddraw_core::creation::DDPF_STENCILBUFFER;
use sake_ddraw_core::depth::HalDepth;
use super::xyz::XyzDrawArgs;
use sake::end::End;
use sake::guest::host_len;
use sake::win::api::unsupported;
use crate::ddraw::cases::DdrawCase;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::{Reply, state};

/// 描ける面か: ビデオメモリにあって、Lock も GetDC もしていない。
///
/// # 契約
/// - 後: 描けるなら真 @test(sake::guests d3d7haltri::the_default_host_matches_windows)
const fn usable(surface: &Surface) -> bool {
    surface.is(DDSCAPS_LOCALVIDMEM) && surface.locks.is_empty() && surface.dc.is_none()
}

/// 面の全体の画素を読む。
///
/// # 契約
/// - 拒む: 面でないか、画素を読めなければ `End`
/// - 後: 面の全体の帯 @test(sake::guests d3d7haltri::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 画素を読むために借りる
fn whole_band(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, id: u32) -> Result<Band, End> {
    let bounds = surface(ctx.dll(), api, id)?.plane.bounds();
    read_surface_band(ctx, api, id, bounds)
}

/// HAL の装置で、画面座標の頂点を描く。
///
/// # 契約
/// - 拒む: HAL の装置でない、測っていない頂点の形・状態・面、形に余りの出る数、読めない頂点や索引なら `End`
/// - 後: 覆った画素が描かれ、深度の比べと書き込みをする設定なら深度の面も変わる。シーンの外でも描く。旗は使わない @test(sake::guests d3d7haltri::the_default_host_matches_windows) @test(sake::guests d3d7halcopy::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 頂点や面を読むために借りる
pub(super) fn draw(ctx: &mut Ctx<'_, '_, Ddraw>, args: XyzDrawArgs) -> Result<Reply, End> {
    let XyzDrawArgs { api, this, primtype, fvf, vertices, count, flags: _, indices } = args;
    let refused = || unsupported(api, DdrawCase::HardwareDevice);
    let dev = any_device7(ctx.dll(), api, this)?;
    let shape = Shape::of(primtype).ok_or_else(refused)?;
    let drawn = indices.map(|(_, index_count)| index_count).absent(Absent::Omitted, count);
    if dev.rasterizer != Rasterizer::Hal || !is_measured_format(fvf) || !is_whole(shape, drawn) {
        return Err(refused());
    }
    let (states, stages, viewport, target) = (dev.states, dev.texstates.clone(), dev.viewport, dev.surface);
    let bound = match dev.textures[..] {
        [] => None,
        [(0, texture)] if texture != target => Some(texture),
        _ => return Err(refused()),
    };
    let onto = surface(ctx.dll(), api, target)?;
    if !usable(onto) || onto.format() != Format::Rgb32 {
        return Err(refused());
    }
    let (plane, zbuffer) = (onto.plane, onto.zbuf());
    let width = u16::try_from(plane.width()).map_err(|_| refused())?;
    let height = u16::try_from(plane.height()).map_err(|_| refused())?;
    // 深度のテストもステンシルも切れていれば、深度の面に触れない。
    let zbuffer = match zbuffer {
        Some(id) => {
            let depth = surface(ctx.dll(), api, id)?;
            let tested = states.get(7) != Some(&0) || states.get(52) != Some(&0) && depth.described.flags & DDPF_STENCILBUFFER != 0;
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
            let source = surface(ctx.dll(), api, texture)?;
            let mipped = source.is(DDSCAPS_MIPMAP);
            if !source.is(DDSCAPS_TEXTURE) || !usable(source) || source.key.is_some() {
                return Err(refused());
            }
            let described = source.described;
            let format = texture_format(PixelMasks { flags: described.flags, four_cc: described.four_cc, bits: described.bits, masks: described.masks }).ok_or_else(refused)?;
            let size = (u16::try_from(source.plane.width()).map_err(|_| refused())?, u16::try_from(source.plane.height()).map_err(|_| refused())?);
            Some((whole_band(ctx, api, texture)?, size, format, mipped))
        }
        None => None,
    };
    let mut depth_band = match zbuffer {
        Some((id, form)) => Some((whole_band(ctx, api, id)?, form)),
        None => None,
    };
    let mut depths = depth_band.as_ref().map(|(band, form)| {
        let lines = Lines { pitch: host_len(band.plane.pitch()), width: host_len(plane.width()) };
        match form {
            HalDepth::Sixteen => widened(&band.bytes, lines),
            HalDepth::Packed { .. } => turned(&band.bytes, lines),
        }
    });
    let stride = fvf_stride(fvf);
    let bytes = read_in(ctx, api, vertices, Run { count, stride }.bytes().ok_or(state("頂点の大きさ"))?)?;
    let order: Vec<usize> = match indices {
        Some((at, index_count)) => {
            let words = read_in(ctx, api, at, Run { count: index_count, stride: 2 }.bytes().ok_or(state("索引の大きさ"))?)?;
            words.as_chunks::<2>().0.iter().map(|two| usize::from(u16::from_le_bytes(*two))).collect()
        }
        None => (0..host_len(count)).collect(),
    };
    let mut band = whole_band(ctx, api, target)?;
    let picture = held.as_ref().map(|(texels, (width, height), format, _)| Picture { width: *width, height: *height, pitch: host_len(texels.plane.pitch()), texels: &texels.bytes, format: *format });
    let scene = Scene { states: &states, stages: &stages, viewport, depth: zbuffer.map(|(_, form)| form), texture: picture };
    // ミップの段のあるテクスチャは、段を選ばない設定 (D3DTFP_NONE) だけを測った。
    if held.as_ref().is_some_and(|(_, _, _, mipped)| *mipped && scene.word(18) != 1) {
        return Err(refused());
    }
    let made = pipeline(&scene).ok_or_else(refused)?;
    let corners: Vec<&[u8]> = bytes.chunks_exact(host_len(stride).max(1)).collect();
    let mut onto = Target {
        width,
        height,
        pitch: host_len(band.plane.pitch()),
        format: sake_raster::fixed3d::Format::of(22).ok_or(state("描画先の形式"))?,
        pixels: &mut band.bytes,
        depths: depths.as_mut().zip(zbuffer).map(|(pixels, (_, form))| Depths { grain: form.grain(), pitch: host_len(plane.width()), pixels, stops_at_far: true }),
    };
    let layout = Layout::of(fvf).ok_or_else(refused)?;
    if made.draw(&mut onto, layout, shape, (&corners, &order)) != Some(true) {
        return Err(refused());
    }
    write_band(ctx, &band)?;
    if let (Some((band, form)), Some(depths)) = (depth_band.as_mut(), depths) {
        let lines = Lines { pitch: host_len(band.plane.pitch()), width: host_len(plane.width()) };
        match form {
            HalDepth::Sixteen => narrow(&depths, &mut band.bytes, lines),
            HalDepth::Packed { .. } => unturned(&depths, &mut band.bytes, lines),
        }
        write_band(ctx, band)?;
    }
    Ok(Reply::Return(DD_OK))
}

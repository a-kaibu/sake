//! HAL の装置の DrawPrimitive のうち、画素の中心がテクセルの中心に当たる四角の写し。
//!
//! 実機 (guest/d3d7halcopy.golden): 同じ大きさのテクスチャを、頂点を半画素ずらした四角で写すと、線形の標本化でも最近傍の標本化でも
//! 描画先はテクセルの色そのものになり、使わない上の 8 ビットは 0 になる。GPU の補間の細かさが見える描き方は受けない。

use sake_num::{Absent, OrAbsent as _};
use super::super::api::{DD_OK, read_in, surface};
use sake_raster::surface::blit;
use sake_raster::surface::plane::Format;
use super::super::transfer::{read_surface_band, write_band};
use sake_ddraw_core::states::state_default;
use sake_ddraw_core::quads::{Cut, Texture, WORDS, quad};
use super::super::{DDSCAPS_LOCALVIDMEM, DDSCAPS_TEXTURE, Device7 as Device7State, Rasterizer, Surface};
use super::any_device7;
use super::xyz::XyzDrawArgs;
use sake::end::End;
use sake::win::api::unsupported;
use crate::ddraw::cases::DdrawCase;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::{Reply, state};

/// 写しの結果を測った装置の状態か: レンダーステートはカリング (22) と照明 (137) の他が既定、テクスチャのステージは段 0 の
/// 標本化とアドレッシングの他が既定。
///
/// # 契約
/// - 後: 測った状態なら真 @test(sake::guests d3d7halcopy::the_default_host_matches_windows)
///
/// 篩型で絞らない: 状態はどの値でも (比べるだけ)
fn measured(dev: &Device7State) -> bool {
    let states = (0..).zip(dev.states).all(|(index, value)| match index {
        22 => matches!(value, 1..=3),
        137 => value == 0,
        _ => value == state_default(Rasterizer::Hal, index).absent(Absent::Unset, 0),
    });
    let stages = dev.texstates.iter().all(|(stage, index, value)| {
        let set = *stage == 0
            && match *index {
                12..=14 => matches!(value, 1 | 3),
                16 | 17 => matches!(value, 1 | 2),
                18 => matches!(value, 1 | 3),
                _ => false,
            };
        set || *value == sake_ddraw_core::texels::texstate_default(*stage, *index)
    });
    states && stages
}

/// 写しに使える面か: ビデオメモリにあって Lock も GetDC もしていない 32 ビットの面で、色のキーも深度の面も持たない。
///
/// # 契約
/// - 後: 使えるなら真 @test(sake::guests d3d7halcopy::the_default_host_matches_windows)
///
/// 篩型で絞らない: 面はどの状態でも (比べるだけ)
fn usable(surface: &Surface) -> bool {
    surface.is(DDSCAPS_LOCALVIDMEM) && surface.format() == Format::Rgb32 && surface.locks.is_empty() && surface.dc.is_none() && surface.key.is_none() && surface.zbuf().is_none()
}

/// HAL の装置で、画面座標の頂点とテクスチャの座標一組 (XYZRHW と TEX1) の四角を描く。
///
/// # 契約
/// - 拒む: HAL の装置でない、頂点四つのストリップでない、索引で描く、測った状態や面でない、画素とテクセルが一対一に当たらない、読めない頂点なら `End`
/// - 後: 四角の中の描画先の画素はテクセルの色 (上の 8 ビットは 0) になり、四角の外は変わらない。カリングが 2 なら何も描かない。シーンの外でも描く。旗は使わない @test(sake::guests d3d7halcopy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頂点や面を読むために借りる
pub(super) fn draw(ctx: &mut Ctx<'_, '_, Ddraw>, args: XyzDrawArgs) -> Result<Reply, End> {
    const D3DPT_TRIANGLESTRIP: u32 = 5;
    const XYZRHW_TEX1: u32 = 0x104;
    const D3DCULL_CW: u32 = 2;
    let XyzDrawArgs { api, this, primtype, fvf, vertices, count, flags: _, indices } = args;
    let refused = || unsupported(api, DdrawCase::HardwareDevice);
    let dev = any_device7(ctx.dll(), api, this)?;
    let culled = dev.states.get(22) == Some(&D3DCULL_CW);
    let target = dev.surface;
    let [(0, texture)] = dev.textures[..] else { return Err(refused()) };
    if dev.rasterizer != Rasterizer::Hal || (primtype, fvf, count) != (D3DPT_TRIANGLESTRIP, XYZRHW_TEX1, 4) || indices.is_some() || !measured(dev) || texture == target {
        return Err(refused());
    }
    let (source, onto) = (surface(ctx.dll(), api, texture)?, surface(ctx.dll(), api, target)?);
    if !source.is(DDSCAPS_TEXTURE) || !usable(source) || !usable(onto) {
        return Err(refused());
    }
    let (plane, bounds) = (source.plane, onto.plane.bounds());
    let width = u16::try_from(plane.width()).map_err(|_| refused())?;
    let height = u16::try_from(plane.height()).map_err(|_| refused())?;
    let bytes = read_in(ctx, api, vertices, 96)?;
    let mut corners = [[0u32; WORDS]; 4];
    for (word, four) in corners.iter_mut().flatten().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*four);
    }
    let (from, to) = quad(&corners, Texture { width, height }).ok_or_else(refused)?;
    let Some(seen) = to.overlap(bounds).filter(|_| !culled) else { return Ok(Reply::Return(DD_OK)) };
    let from = Cut { from, to, seen }.source().ok_or(state("四角のテクセルの矩形"))?;
    let texels = read_surface_band(ctx, api, texture, from)?;
    let mut band = read_surface_band(ctx, api, target, seen)?;
    blit::copy_units(&mut band.bytes, band.plane, band.rect, &texels.bytes, texels.plane, texels.rect).ok_or(state("四角の写し"))?;
    blit::clear_high_bits(&mut band.bytes, band.plane, band.rect).ok_or(state("四角の上の 8 ビット"))?;
    write_band(ctx, &band)?;
    Ok(Reply::Return(DD_OK))
}

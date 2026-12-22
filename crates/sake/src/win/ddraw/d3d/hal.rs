//! HAL の装置の DrawPrimitive のうち、画素の中心がテクセルの中心に当たる四角の写し。
//!
//! 実機 (guest/d3d7halcopy.golden): 同じ大きさのテクスチャを、頂点を半画素ずらした四角で写すと、線形の標本化でも最近傍の標本化でも
//! 描画先はテクセルの色そのものになり、使わない上の 8 ビットは 0 になる。GPU の補間の細かさが見える描き方は受けない。

use super::super::api::{DD_OK, read_in, surface};
use super::super::blit::{self, Format, Rect, Transfer};
use super::super::memory::Memory;
use super::super::surface::{read_surface_band, write_band};
use super::super::tables::state_default;
use super::super::{Device7 as Device7State, Rasterizer, Role, Surface, raster};
use super::any_device7;
use super::xyz::XyzDrawArgs;
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::DdrawCase;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::{Reply, state};

/// 写しに使う頂点 (x・y・z・rhw・u・v の f32 のビット) の語の数。
const WORDS: usize = 6;

/// 画素の境の半画素手前の座標から、境の番号を求める。
///
/// # 契約
/// - 拒む: 整数から 0.5 を引いた値でないか、整数が i32 に収まらなければ `None` @kani(ddraw_hal_edges_are_half_a_pixel_early)
/// - 後: 座標に 0.5 を足した整数 @kani(ddraw_hal_edges_are_half_a_pixel_early)
///
/// 篩型で絞らない: ビットはどの値でも (NaN と無限も None で返す全関数)
#[flux_rs::spec(fn(u32) -> Option<i32>)]
pub(in crate::win::ddraw) fn pixel_edge(bits: u32) -> Option<i32> {
    let doubled = raster::fixed(bits)?.checked_add(1 << 31)?;
    if doubled & 0xffff_ffff != 0 {
        return None;
    }
    i32::try_from(doubled >> 32).ok()
}

/// テクスチャの座標から、大きさ `size` のテクスチャのテクセルの境の番号を求める。
///
/// # 契約
/// - 拒む: 座標が「0 から `size` までの整数 ÷ `size`」を f32 に丸めた値のどれでもなければ `None` @kani(ddraw_hal_texels_come_back)
/// - 後: その整数 @kani(ddraw_hal_texels_come_back)
///
/// 篩型で絞らない: ビットと大きさはどの値でも (届かなければ None で返す全関数)
#[flux_rs::spec(fn(u32, u16) -> Option<u16>)]
pub(in crate::win::ddraw) fn texel_edge(bits: u32, size: u16) -> Option<u16> {
    let scaled = raster::fixed(bits)?.checked_mul(i128::from(size))?.checked_add(1 << 31)?;
    let at = u16::try_from(scaled >> 32).ok()?;
    let exact = (f32::from(at) / f32::from(size)).to_bits();
    if at <= size && exact == bits { Some(at) } else { None }
}

/// 三角形のストリップの四角 (左上・右上・左下・右下) が、テクスチャの同じ大きさの矩形を写すなら、その転送。
///
/// # 契約
/// - 拒む: 奥行と rhw が 1 でない、角が半画素ずれの矩形でない、テクスチャの座標がテクセルの境でない、二つの矩形の大きさが違うか空なら `None` @test(only_aligned_quads_are_copies)
/// - 後: テクスチャの矩形と描画先の矩形 (描画先からはみ出してもよい) @test(only_aligned_quads_are_copies)
///
/// 篩型で絞らない: 頂点の語はどの値でも (届かなければ None で返す全関数)
#[flux_rs::spec(fn(&[[u32; _]; 4], u16, u16) -> Option<Transfer>)]
pub(in crate::win::ddraw) fn quad(corners: &[[u32; WORDS]; 4], width: u16, height: u16) -> Option<Transfer> {
    const ONE: u32 = 0x3f80_0000;
    let [[left, top, ..], _, _, [right, bottom, ..]] = *corners;
    let [[.., from_left, from_top], _, _, [.., from_right, from_bottom]] = *corners;
    let ends = [(left, from_left, top, from_top), (right, from_right, top, from_top), (left, from_left, bottom, from_bottom), (right, from_right, bottom, from_bottom)];
    for (corner, (x, u, y, v)) in corners.iter().zip(ends) {
        if *corner != [x, y, ONE, ONE, u, v] {
            return None;
        }
    }
    let to = Rect { left: pixel_edge(left)?, top: pixel_edge(top)?, right: pixel_edge(right)?, bottom: pixel_edge(bottom)? };
    let from = Rect {
        left: i32::from(texel_edge(from_left, width)?),
        top: i32::from(texel_edge(from_top, height)?),
        right: i32::from(texel_edge(from_right, width)?),
        bottom: i32::from(texel_edge(from_bottom, height)?),
    };
    let (wide, high) = (from.width().filter(|wide| *wide > 0)?, from.height().filter(|high| *high > 0)?);
    if to.width() == Some(wide) && to.height() == Some(high) { Some(Transfer { from, to, key: None }) } else { None }
}

/// 写しの結果を測った装置の状態か: レンダーステートはカリング (22) と照明 (137) の他が既定、テクスチャのステージは段 0 の
/// 標本化とアドレッシングの他が既定。
///
/// # 契約
/// - 後: 測った状態なら真 @test(sake::guests d3d7halcopy::the_default_host_matches_windows)
///
/// 篩型で絞らない: 状態はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Device7State) -> bool)]
fn measured(dev: &Device7State) -> bool {
    let states = (0..).zip(dev.states).all(|(index, value)| match index {
        22 => matches!(value, 1..=3),
        137 => value == 0,
        _ => value == state_default(Rasterizer::Hal, index).unwrap_or(0),
    });
    let stages = dev.texstates.iter().all(|(stage, index, value)| {
        let set = *stage == 0
            && match *index {
                12..=14 => matches!(value, 1 | 3),
                16 | 17 => matches!(value, 1 | 2),
                18 => matches!(value, 1 | 3),
                _ => false,
            };
        set || *value == super::super::texstate_default(*stage, *index)
    });
    states && stages
}

/// 写しに使える面か: ビデオメモリにあって Lock も GetDC もしていない 32 ビットの面で、色のキーも深度の面も持たない。
///
/// # 契約
/// - 後: 使えるなら真 @test(sake::guests d3d7halcopy::the_default_host_matches_windows)
///
/// 篩型で絞らない: 面はどの状態でも (比べるだけ)
#[flux_rs::spec(fn(&Surface) -> bool)]
fn usable(surface: &Surface) -> bool {
    let local = matches!(surface.role, Role::Offscreen { memory: Memory::Local, .. });
    local && surface.format() == Format::Rgb32 && surface.locks.is_empty() && surface.dc.is_none() && surface.key.is_none() && surface.zbuf.is_none()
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
    if !source.is_texture() || !usable(source) || !usable(onto) {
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
    let Transfer { from, to, key } = quad(&corners, width, height).ok_or_else(refused)?;
    let Some(seen) = to.overlap(bounds).filter(|_| !culled) else { return Ok(Reply::Return(DD_OK)) };
    let shift = |a: i32, b: i32| a.checked_sub(b).ok_or(state("四角の矩形のずれ"));
    let from = seen.moved(shift(from.left, to.left)?, shift(from.top, to.top)?).ok_or(state("四角のテクセルの矩形"))?;
    let texels = read_surface_band(ctx, api, texture, from)?;
    let mut band = read_surface_band(ctx, api, target, seen)?;
    let transfer = Transfer { from: texels.rect, to: band.rect, key };
    blit::copy(&mut band.bytes, band.plane, &texels.bytes, texels.plane, transfer, None).ok_or(state("四角の写し"))?;
    blit::clear_high_bits(&mut band.bytes, band.plane, band.rect).ok_or(state("四角の上の 8 ビット"))?;
    write_band(ctx, &band)?;
    Ok(Reply::Return(DD_OK))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 描画先の (3, 5) へ、40x24 のテクスチャの (8, 4) から 20x10 を写す四角。
    fn corners() -> [[u32; WORDS]; 4] {
        let corner = |x: f32, y: f32| [2.5 + x, 4.5 + y, 1.0, 1.0, (8.0 + x) / 40.0, (4.0 + y) / 24.0].map(f32::to_bits);
        [corner(0.0, 0.0), corner(20.0, 0.0), corner(0.0, 10.0), corner(20.0, 10.0)]
    }

    #[test]
    fn only_aligned_quads_are_copies() {
        let good = corners();
        let want = Transfer { from: Rect { left: 8, top: 4, right: 28, bottom: 14 }, to: Rect { left: 3, top: 5, right: 23, bottom: 15 }, key: None };
        assert_eq!(quad(&good, 40, 24), Some(want));
        assert_eq!(quad(&good, 41, 24), None);
        for at in 0..4 {
            for word in 0..WORDS {
                let mut bent = good;
                bent[at][word] ^= 1;
                assert_eq!(quad(&bent, 40, 24), None, "頂点 {at} の語 {word}");
            }
        }
        let [a, b, c, d] = good;
        assert_eq!(quad(&[b, a, d, c], 40, 24), None);
        assert_eq!(quad(&[a, a, a, a], 40, 24), None);
    }
}

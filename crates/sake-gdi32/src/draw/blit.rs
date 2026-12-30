//! GradientFill と、同じ crate の旧い形の関数が画素を写す口。画面の間の転送は [`sake_gdi32_core::drawing::transfer`]。
use sake_raster::geom::Point;
use sake::guest::Va;
use sake::win::args::{DataLength, Hdc, Number};

use crate::cases::Gdi32Case;
use sake_raster::gdi::gradient::{self, Corner};
use sake_gdi32_core::blt::{Figures, Gradient};
use crate::mapping::{Mapped as _, Shift};
use sake_gdi32_core::blt::{self, Source};
use super::*;
use sake_gdi32_core::transfer::{Elements, vertex_bytes};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::Gdi;

/// 転送元の画素を ROP で転送先の clip と重なる矩形へ写し ([`blt::blit`])、写した画素の数をホストへ知らせる。
pub(super) fn blit(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, source: Source<'_>, raster: (u8, &Pattern)) -> Result<(), End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    let copied = blt::blit(gdi, &mut sake::win::step::Guest::new(env, process), target, area, source, raster).map_err(|halt| stopped(api, halt))?;
    ctx.env().drew(copied);
    Ok(())
}

/// TRIVERTEX: 位置と、16 ビットの赤・緑・青・アルファ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Vertex {
    /// 論理の座標。
    at: [i32; 2],
    /// 青・緑・赤・アルファ (書く 32 ビットの画素のバイトの順)。
    colors: [u16; 4],
}

impl Vertex {
    /// TRIVERTEX の 16 バイトを読む。
    ///
    /// # 契約
    /// - 後: 位置と、青・緑・赤・アルファの順の色 @test(sake::guests gdigrad::the_default_host_matches_windows)
    const fn read(bytes: &[u8; 16]) -> Vertex {
        let [x0, x1, x2, x3, y0, y1, y2, y3, r0, r1, g0, g1, b0, b1, a0, a1] = *bytes;
        Vertex {
            at: [i32::from_le_bytes([x0, x1, x2, x3]), i32::from_le_bytes([y0, y1, y2, y3])],
            colors: [u16::from_le_bytes([b0, b1]), u16::from_le_bytes([g0, g1]), u16::from_le_bytes([r0, r1]), u16::from_le_bytes([a0, a1])],
        }
    }

    /// 装置の座標の頂点にする。座標の和は 32 ビットで折り返す。
    ///
    /// # 契約
    /// - 後: `shift` でずらした位置と同じ色 @test(sake::guests msimg::the_default_host_matches_windows)
    fn placed(&self, shift: &Shift) -> Corner {
        let Point { x, y } = shift.point(self.at[0], self.at[1]);
        let low = |value: i64| {
            let [a, b, c, d, ..] = value.to_le_bytes();
            i32::from_le_bytes([a, b, c, d])
        };
        Corner { x: low(x), y: low(y), color: self.colors }
    }
}

/// GRADIENT_FILL_RECT_V。
const RECT_V: u32 = 1;
/// GRADIENT_FILL_TRIANGLE。
const TRIANGLES: u32 = 2;

/// GradientFill と GdiGradientFill: 矩形と三角形のグラデーション。
///
/// 実機で測った規則 (guest/gdigrad.golden、guest/msimg.golden、guest/gradtri.golden、guest/gradrect.golden):
/// - 矩形は頂点の番号の組で、頂点の論理の座標が左上を含み右下を含まない矩形を決める。縦 (RECT_V) なら色は y だけで変わる。
/// - 矩形の番号が頂点の数と等しい要素は何も描かず、超える要素があれば全体が何も描かずに FALSE。三角形は等しい番号でも FALSE。
/// - 色の歩みは [`gradient`]、16 ビットの面の並びは [`Ink`] の規則。
///
/// # 契約
/// - 拒む: DC でないハンドル、読めない頂点か要素、番号の色の面で逆引きの表に書かれないますの色なら `End`
/// - 後: NULL の DC・頂点・要素、0 の数、知らない形は ERROR_INVALID_PARAMETER で FALSE。番号が頂点の数を超える (三角形は以上の) 要素があるか、座標が ±2^27 の外なら最後のエラーを変えずに FALSE。他は clip の中を塗る。矩形は TRUE、三角形は最後に掛かった三角形に面積があれば TRUE @test(sake::guests msimg::the_default_host_matches_windows) @test(sake::guests gdigrad::the_default_host_matches_windows) @test(sake::guests gradtri::the_default_host_matches_windows) @test(sake::guests gradrect::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 頂点を読むために借りるか、前の図形を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Hdc, Va, DataLength, Va, DataLength, Number)) -> Result<Reply, End>)]
pub fn fill_gradient(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (dc, vertices, nvertices, elements, nelements, mode): (Hdc, Va, DataLength, Va, DataLength, Number)) -> Result<Reply, End> {
    if dc.0 == 0 || vertices.get() == 0 || elements.get() == 0 || nvertices.0 == 0 || nelements.0 == 0 || mode.0 > TRIANGLES {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), vertices, vertex_bytes(nvertices.0)).or_unsupported(api, Gdi32Case::UnreadableVertex)?;
    let corners: Vec<Vertex> = bytes.as_chunks::<16>().0.iter().map(Vertex::read).collect();
    let width: u32 = if mode.0 == TRIANGLES { 3 } else { 2 };
    let length = Elements { count: nelements.0, corners: width }.bytes();
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), elements, length).or_unsupported(api, Gdi32Case::UnreadableElement)?;
    let indices: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    let limit = if mode.0 == TRIANGLES { nvertices.0 } else { nvertices.0.saturating_add(1) };
    if indices.iter().any(|&index| index >= limit) {
        return Ok(Reply::Return(FALSE));
    }
    let target = draw_target(ctx, api, dc.0)?;
    let shift = target.dc.shift(api)?;
    let corners: Vec<Corner> = corners.iter().map(|vertex| vertex.placed(&shift)).collect();
    let Some(extent) = gradient::extent(&corners, indices.iter().copied()) else { return Ok(Reply::Return(FALSE)) };
    let clipped = target.clip.intersect(extent);
    let Some(bounds) = clipped.bounds() else { return Ok(Reply::Return(TRUE)) };
    let halftone_palette = ctx.dll().halftone_palette(target.dc.palette);
    let figures = if mode.0 == TRIANGLES {
        let mesh: Vec<[u32; 3]> = indices.as_chunks::<3>().0.to_vec();
        Figures::Triangles(mesh)
    } else {
        Figures::Rectangles { pairs: indices.as_chunks::<2>().0.to_vec(), vertical: mode.0 == RECT_V }
    };
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    let drawn = Gradient { corners, figures, extent, halftone_palette }.draw(gdi, &mut sake::win::step::Guest::new(env, process), &target, &clipped, bounds).map_err(|halt| stopped(api, halt))?;
    Ok(Reply::Return(if drawn { TRUE } else { FALSE }))
}

/// # 契約
/// - 拒む: [`fill_gradient`] の拒むもの
/// - 後: [`fill_gradient`] の答え @test(sake::guests gdigrad::the_default_host_matches_windows) @test(sake::guests msimg::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `fill_gradient` に従う
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength, Va, DataLength, Number)) -> Result<Reply, End>)]
pub(crate) fn gradient_fill(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Va, DataLength, Va, DataLength, Number)) -> Result<Reply, End> {
    fill_gradient(ctx, "GdiGradientFill", args)
}

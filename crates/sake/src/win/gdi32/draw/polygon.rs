//! 多角形: 辺の表による走査の塗り、Polygon・PolyPolygon。

use sake_num::Clamped;
use crate::guest::Va;
use crate::win::args::{DataLength, Hdc, Number};
use crate::win::cases::Gdi32Case;
use super::*;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// 多角形の走査線の塗り。全ての loop の辺を X11 型の整数走査で進め、偶奇 (ALTERNATE) か
/// 向きの数 (WINDING) で対にして、間を左端を含み右端を含まず塗る。
///
/// # 契約
/// - 前: `loops` の頂点は装置の座標
/// - 拒む: `paint` の拒むものは `End`
/// - 後: 測った規則で loop を塗る @test(sake::guests gdipoly::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `paint` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, &[Vec<(i64, i64)>], bool, &Pattern, bool) -> Result<(), End>)]
pub(super) fn scan_fill(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, loops: &[Vec<(i64, i64)>], winding: bool, pat: &Pattern, hollow: bool) -> Result<(), End> {
    if hollow {
        return Ok(());
    }
    let rows = raster::rows(loops, winding, 0..i64::from(target.pixels.layout().height()));
    fill_fixed_rows_pattern(ctx, target, &rows, pat)
}

/// loop の辺をペンで引く (閉じる辺も)。
///
/// # 契約
/// - 前: `verts` は装置の座標
/// - 拒む: `draw_line` の拒むものは `End`
/// - 後: 辺を引く @test(sake::guests gdipoly::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `draw_line` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, &[(i64, i64)], u32) -> Result<(), End>)]
pub(super) fn draw_loop(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, verts: &[(i64, i64)], color: u32) -> Result<(), End> {
    let n = verts.len();
    for i in 0..n {
        let next = if i.checked_add(1) == Some(n) { 0 } else { i.checked_add(1).unwrap_or(0) };
        let (Some(&from), Some(&to)) = (verts.get(i), verts.get(next)) else { continue };
        draw_line(ctx, target, from, to, color)?;
    }
    Ok(())
}

/// GDI の Polygon: 多角形の中をブラシで塗り、辺をペンで引く。
///
/// 実機で測った規則 (guest/gdipoly.golden):
/// - 走査線は整数の y で、辺との交点を集めて対にし、ceil(lo)≦x<ceil(hi) を塗る。
/// - 辺は線の規則 (終点を含まない) で引く。閉じる辺も引く。
/// - 頂点が 2 つより少なければ FALSE。DC が NULL なら FALSE。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn polygon(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (Hdc, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "Polygon";
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if count.0 < 2 {
        return Ok(Reply::Return(FALSE));
    }
    let target = draw_target(ctx, API, dc.0)?;
    // 頂点を読んで装置の座標にする。
    // 読めない点の列はエラーを変えずに FALSE (guest/gdibadptr.golden の poly)。
    let Some(verts) = read_readable_points(ctx, API, &target, points.get(), count.0)? else { return Ok(Reply::Return(FALSE)) };
    let frame = pen_frame(ctx, API, &target)?;
    let brush = selected_brush(ctx, &target.dc)?;
    let winding = target.dc.attributes.polyfill == 2;
    let pat = pattern(ctx.dll(), API, brush, &target)?.ok_or(unsupported(API, Gdi32Case::RopWithHollowBrush))?;
    let hollow = matches!(brush, Brush::Hollow);
    scan_fill(ctx, &target, std::slice::from_ref(&verts), winding, &pat, hollow)?;
    if let Some(color) = frame {
        draw_loop(ctx, &target, &verts, color)?;
    }
    Ok(Reply::Return(TRUE))
}

/// GDI の PolyPolygon: 複数の多角形を1度に塗り辺を引く。走査は全ての辺を集めて行う (重なりも偶奇か向きの数)。
///
/// # 契約
/// - 前: `points` に POINT の並びが合計の数だけ、`counts` に多角形ごとの頂点の数が `npoly` だけゲストのメモリにある
/// - 拒む: DC でない、読めない点か数、頂点が 2 つより少ない多角形、実線でないか太いペン、色表が空の DIB、帯を読み書きできなければ `End`
/// - 後: 測った規則で塗り辺を引いて TRUE。DC が NULL、`npoly` が 1 より少なければ FALSE @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Va, Number)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn poly_polygon(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, counts, npoly): (Hdc, Va, Va, Number)) -> Result<Reply, End> {
    const API: &str = "PolyPolygon";
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if npoly.0 < 1 {
        return Ok(Reply::Return(FALSE));
    }
    let target = draw_target(ctx, API, dc.0)?;
    // 多角形ごとの頂点の数を読む。
    let mut ns = Vec::new();
    let mut total = 0u32;
    for i in 0..npoly.0 {
        let addr = counts.checked_add(i.checked_mul(4).ok_or(state("数の場所"))?).ok_or(state("数の場所"))?;
        let bytes = abi::read_vec(ctx.core().process, ctx.env(), addr, 4).or_unsupported(API, Gdi32Case::UnreadableCount)?;
        let n = u32::from_le_bytes(<[u8; 4]>::try_from(bytes.as_slice()).map_err(|_| unsupported(API, Gdi32Case::UnreadableCount))?);
        if n < 2 {
            return Err(unsupported(API, Gdi32Case::PolygonUnderTwoVertices));
        }
        total = total.checked_add(n).ok_or(unsupported(API, Gdi32Case::TooManyVertices))?;
        ns.push(n);
    }
    let all = read_points(ctx, API, &target, points.get(), total)?;
    // loop に分ける。
    let mut loops: Vec<Vec<(i64, i64)>> = Vec::new();
    let mut at = 0usize;
    for n in &ns {
        let len = usize::clamped(*n);
        loops.push(all.iter().skip(at).take(len).copied().collect());
        at = at.saturating_add(len);
    }
    let frame = pen_frame(ctx, API, &target)?;
    let brush = selected_brush(ctx, &target.dc)?;
    let winding = target.dc.attributes.polyfill == 2;
    let pat = pattern(ctx.dll(), API, brush, &target)?.ok_or(unsupported(API, Gdi32Case::RopWithHollowBrush))?;
    let hollow = matches!(brush, Brush::Hollow);
    scan_fill(ctx, &target, &loops, winding, &pat, hollow)?;
    if let Some(color) = frame {
        for verts in &loops {
            draw_loop(ctx, &target, verts, color)?;
        }
    }
    Ok(Reply::Return(TRUE))
}

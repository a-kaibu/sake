//! 多角形: 辺の表による走査の塗り、Polygon・PolyPolygon。

use sake_num::Clamped;
use crate::guest::Va;
use crate::win::args::{DataLength, Hdc, Number};
use crate::win::cases::Gdi32Case;
use sake_raster::gdi::figure::{Figure, Spot, whole};

use super::*;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::Gdi;
use crate::win::gdi32::dash::Phase;

/// 最初の頂点から閉じる辺まで、loop の辺の画素を順に並べたもの。
fn loop_spots(verts: &[(i64, i64)]) -> Result<Vec<(i64, i64)>, End> {
    let closed: Vec<Spot> = verts.iter().chain(verts.first()).map(|&at| whole(at)).collect();
    path_spots(&closed)
}

/// loop の中を選んだブラシで一度に塗り、それぞれの辺を選んだペンで引く。
///
/// # 契約
/// - 前: `loops` の頂点は装置の座標、`canvas` は描ける面
/// - 拒む: `pen_frame`・`pattern`・`stroke` の拒むものは `End`
/// - 後: 中空のブラシなら塗らず、PS_NULL なら辺を引かない。辺の破線は loop ごとに位相 0 から始まる @test(sake::guests gdipoly::the_default_host_matches_windows) @test(sake::guests gdidash::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の画素を書いた後で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (描く先は呼び出し側が確かめた)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Canvas, &[Vec<(i64, i64)>]) -> Result<(), End>)]
fn draw_loops(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas, loops: &[Vec<(i64, i64)>]) -> Result<(), End> {
    let target = canvas.target();
    let frame = pen_frame(ctx, api, canvas)?;
    let brush = selected_brush(ctx, &target.dc)?;
    if let Some(pat) = pattern(ctx.dll(), api, brush, target)? {
        let rows = raster::rows(loops, target.dc.attributes.polyfill == 2, 0..i64::from(target.pixels.layout().height()));
        fill_fixed_rows_pattern(ctx, target, &rows, &pat)?;
    }
    if let Some(pen) = frame {
        for verts in loops {
            stroke(ctx, api, canvas, &pen, Phase::Afresh, &loop_spots(verts)?)?;
        }
    }
    Ok(())
}

/// 装置の座標の loop を、記録の途中ならパスの閉じた図形にし、他では描く。
fn put_loops(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, sink: &Sink, loops: &[Vec<(i64, i64)>]) -> Result<(), End> {
    match sink {
        Sink::Path(tape) => tape.record(ctx, |path| {
            for verts in loops {
                let verts: Vec<Spot> = verts.iter().copied().map(whole).collect();
                path.add(Figure::polyline(&verts, true));
            }
        }),
        Sink::Canvas(canvas) => draw_loops(ctx, api, canvas, loops),
    }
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
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    if let Some(reply) = too_few(ctx, count, 2)? {
        return Ok(reply);
    }
    let sink = sink(ctx, API, dc)?;
    // 頂点を読んで装置の座標にする。
    // 読めない点の列はエラーを変えずに FALSE (guest/gdibadptr.golden の poly)。
    let Some(verts) = read_readable_points(ctx, sink.shift(API)?, points.get(), count.0)? else { return Ok(Reply::Return(FALSE)) };
    put_loops(ctx, API, &sink, &[verts])?;
    Ok(Reply::Return(TRUE))
}

/// GDI の PolyPolygon: 複数の多角形を1度に塗り辺を引く。走査は全ての辺を集めて行う (重なりも偶奇か向きの数)。
///
/// # 契約
/// - 前: `points` に POINT の並びが合計の数だけ、`counts` に多角形ごとの頂点の数が `npoly` だけゲストのメモリにある
/// - 拒む: DC でない、読めない点か数、頂点が 2 つより少ない多角形、太いペン、色表が空の DIB、帯を読み書きできなければ `End`
/// - 後: 測った規則で塗り辺を引いて TRUE。DC が NULL、`npoly` が 1 より少なければ FALSE @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Va, Number)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn poly_polygon(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, counts, npoly): (Hdc, Va, Va, Number)) -> Result<Reply, End> {
    const API: &str = "PolyPolygon";
    if dc.0 == 0 || npoly.0 < 1 {
        return Ok(Reply::Return(FALSE));
    }
    let sink = sink(ctx, API, dc)?;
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
    let all = read_points(ctx, API, sink.shift(API)?, points.get(), total)?;
    // loop に分ける。
    let mut loops: Vec<Vec<(i64, i64)>> = Vec::new();
    let mut at = 0usize;
    for n in &ns {
        let len = usize::clamped(*n);
        loops.push(all.iter().skip(at).take(len).copied().collect());
        at = at.saturating_add(len);
    }
    put_loops(ctx, API, &sink, &loops)?;
    Ok(Reply::Return(TRUE))
}

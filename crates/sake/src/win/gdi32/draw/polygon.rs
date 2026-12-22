//! 多角形: 辺の表による走査の塗り、Polygon・PolyPolygon。

use crate::win::cases::Gdi32Case;
use super::*;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// X11 型の整数の走査変換で進める多角形の辺。GDI は有理数の交点を毎行求めるのではなく、
/// 辺の x をこの増分規則で進める (kikizake lines-32 の polygon 60 件と random-34 で実測)。
///
/// # 契約
/// - 前: `ymax` は辺の最後の走査線。`m`・`m1` は整数の傾きの床とその隣
/// - 後: 現在の走査線の x と、次へ進めるための誤差
pub(crate) struct ScanEdge {
    pub(crate) ymax: i64,
    pub(crate) x: i64,
    m: i64,
    m1: i64,
    incr1: i64,
    incr2: i64,
    d: i64,
    pub(crate) down: bool,
}

impl ScanEdge {
    /// 上端から下端までの辺を作る。
    ///
    /// # 契約
    /// - 前: `top.1 < bottom.1`。`down` は多角形の頂点の順でこの辺が下へ進むなら真
    /// - 後: 上端の走査線の x を持つ辺
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn((i64, i64), (i64, i64), bool) -> ScanEdge)]
    pub(crate) fn new(top: (i64, i64), bottom: (i64, i64), down: bool) -> ScanEdge {
        let dy = bottom.1.saturating_sub(top.1);
        let dx = bottom.0.saturating_sub(top.0);
        // Rust の `/` は C と同じく 0 へ切り捨てる。
        let m = if dy == 0 { 0 } else { dx.checked_div(dy).unwrap_or(0) };
        let (m1, incr1, incr2, d) = if dx < 0 {
            let m1 = m.saturating_sub(1);
            (m1, dx.saturating_neg().saturating_mul(2).saturating_add(dy.saturating_mul(2).saturating_mul(m1)), dx.saturating_neg().saturating_mul(2).saturating_add(dy.saturating_mul(2).saturating_mul(m)), m.saturating_mul(2).saturating_mul(dy).saturating_sub(dx.saturating_mul(2)).saturating_sub(dy.saturating_mul(2)))
        } else {
            let m1 = m.saturating_add(1);
            (m1, dx.saturating_mul(2).saturating_sub(dy.saturating_mul(2).saturating_mul(m1)), dx.saturating_mul(2).saturating_sub(dy.saturating_mul(2).saturating_mul(m)), m.saturating_neg().saturating_mul(2).saturating_mul(dy).saturating_add(dx.saturating_mul(2)))
        };
        ScanEdge { ymax: bottom.1.saturating_sub(1), x: top.0, m, m1, incr1, incr2, d, down }
    }

    /// 次の走査線へ進める。
    ///
    /// # 契約
    /// - 後: x と誤差を次の走査線の値にする
    /// - 変える: self
    pub(crate) const fn step(&mut self) {
        let up = if self.m1 > 0 { self.d > 0 } else { self.d >= 0 };
        if up {
            self.x = self.x.saturating_add(self.m1);
            self.d = self.d.saturating_add(self.incr1);
        } else {
            self.x = self.x.saturating_add(self.m);
            self.d = self.d.saturating_add(self.incr2);
        }
    }
}

/// x 順の active edge table へ入れる。同じ x では後から来た辺を先にする。
///
/// # 契約
/// - 前: `active` は x 順
/// - 後: `edge` を入れても x 順
/// - 変える: active
pub(crate) fn insert_scan_edge(active: &mut Vec<ScanEdge>, edge: ScanEdge) {
    let at = active.iter().position(|other| other.x >= edge.x).unwrap_or(active.len());
    active.insert(at, edge);
}

/// 走査線の区間を整える: 空を落とし、重なるか接する区間を畳む。
///
/// # 契約
/// - 後: x 順の重ならない区間
/// - 変える: spans
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&mut Vec<(i64, i64)>))]
pub(crate) fn normalize_spans(spans: &mut Vec<(i64, i64)>) {
    spans.retain(|&(l, r)| l < r);
    spans.sort_unstable();
    let mut out: Vec<(i64, i64)> = Vec::new();
    for (l, r) in spans.iter().copied() {
        match out.last_mut() {
            Some(last) if l <= last.1 => last.1 = last.1.max(r),
            _ => out.push((l, r)),
        }
    }
    *spans = out;
}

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
    let mut buckets: std::collections::BTreeMap<i64, Vec<ScanEdge>> = std::collections::BTreeMap::new();
    let mut ymax = i64::MIN;
    for verts in loops.iter().filter(|verts| verts.len() >= 2) {
        for (i, current) in verts.iter().copied().enumerate() {
            let previous = if i == 0 { verts.last().copied().unwrap_or(current) } else { verts.get(i.saturating_sub(1)).copied().unwrap_or(current) };
            if previous.1 == current.1 {
                continue;
            }
            let (top, bottom, down) = if previous.1 > current.1 { (current, previous, false) } else { (previous, current, true) };
            let edge = ScanEdge::new(top, bottom, down);
            ymax = ymax.max(edge.ymax.saturating_add(1));
            let bucket = buckets.entry(top.1).or_default();
            let at = bucket.iter().position(|other| other.x >= edge.x).unwrap_or(bucket.len());
            bucket.insert(at, edge);
        }
    }
    let Some(ymin) = buckets.keys().next().copied() else { return Ok(()) };
    if ymax == i64::MIN {
        return Ok(());
    }
    let mut active: Vec<ScanEdge> = Vec::new();
    let mut y = ymin;
    while y < ymax {
        if let Some(bucket) = buckets.remove(&y) {
            for edge in bucket {
                insert_scan_edge(&mut active, edge);
            }
        }
        let mut spans: Vec<(i64, i64)> = Vec::new();
        if winding {
            let mut depth: i64 = 0;
            let mut start: Option<i64> = None;
            for edge in &active {
                let was = depth != 0;
                depth = depth.saturating_add(if edge.down { 1 } else { -1 });
                match (was, depth != 0) {
                    (false, true) => start = Some(edge.x),
                    (true, false) => {
                        if let Some(lo) = start.take() {
                            spans.push((lo, edge.x));
                        }
                    }
                    _ => {}
                }
            }
        } else {
            for pair in active.chunks(2) {
                if let [lo, hi] = pair {
                    spans.push((lo.x, hi.x));
                }
            }
        }
        normalize_spans(&mut spans);
        if !hollow {
            for (left, right) in spans {
                let area = Area { left, top: y, right, bottom: y.saturating_add(1) };
                for part in target.clip.intersect(area).areas() {
                    let part = *part;
                    paint(ctx, &target.pixels, part, |px, py, old| Ok(scan_fill_value(target, px, pat.at(px, py), old)))?;
                }
            }
        }
        active.retain_mut(|edge| {
            if edge.ymax == y {
                return false;
            }
            edge.step();
            true
        });
        // x が入れ替わった分だけ安定な整列で戻す。
        active.sort_by_key(|edge| edge.x);
        y = y.saturating_add(1);
    }
    Ok(())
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
///
/// # 契約
/// - 前: `points` に POINT の並びが count だけゲストのメモリにある
/// - 拒む: DC でない、実線でないか太いペン、色表が空の DIB、帯を読み書きできなければ `End`
/// - 後: 測った規則で塗り辺を引いて TRUE。DC が NULL、頂点が 2 つより少ないなら FALSE。
///   読めない点はエラーを変えずに FALSE (membad プローブの poly.in_*)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn polygon(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "Polygon";
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if count < 2 {
        return Ok(Reply::Return(FALSE));
    }
    if crate::win::gdi32::path::is_recording(ctx, dc) {
        crate::win::gdi32::pathrec::record_polyline(ctx, dc, points, count, true);
        return Ok(Reply::Return(TRUE));
    }
    let target = draw_target(ctx, API, dc)?;
    // 頂点を読んで装置の座標にする。
    let Some(verts) = read_points(ctx, API, &target, points, count)? else {
        return Ok(Reply::Return(FALSE));
    };
    // 実機: 破線のペンの枠は最初の頂点から位相 0 で始まり、頂点の順に連続する破線 —
    // 上辺は 18on から始まる (membad プローブの dashpoly2)。線の基盤の位相の連続と同じ規則。
    let pen = pen_draw(ctx, API, &target.pixels, &target.dc)?;
    let frame = cosmetic_frame(API, &pen)?;
    let brush = selected_brush(ctx, &target.dc)?;
    let winding = target.dc.attributes.polyfill == 2;
    let pat = pattern(API, brush, &target.pixels, &target.dc.attributes)?;
    let hollow = matches!(brush, Brush::Hollow);
    scan_fill(ctx, &target, std::slice::from_ref(&verts), winding, &pat, hollow)?;
    match frame {
        CosmeticFrame::Dashed => {
            let end = draw_dashed_loop(ctx, &target, &verts, &pen)?;
            if let Some(current) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
                current.attributes.dash = end;
            }
        }
        CosmeticFrame::Solid(color) => draw_loop(ctx, &target, &verts, color)?,
        CosmeticFrame::Hollow => {}
    }
    Ok(Reply::Return(TRUE))
}

/// GDI の PolyPolygon: 複数の多角形を1度に塗り辺を引く。走査は全ての辺を集めて行う (重なりも偶奇か向きの数)。
///
/// # 契約
/// - 前: `points` に POINT の並びが合計の数だけ、`counts` に多角形ごとの頂点の数が `npoly` だけゲストのメモリにある
/// - 拒む: DC でない、読めない数、頂点が 2 つより少ない多角形、実線でないか太いペン、色表が空の DIB、帯を読み書きできなければ `End`
/// - 後: 測った規則で塗り辺を引いて TRUE。DC が NULL、`npoly` が 1 より少なければ FALSE @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn poly_polygon(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, counts, npoly): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "PolyPolygon";
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if npoly < 1 {
        return Ok(Reply::Return(FALSE));
    }
    let target = draw_target(ctx, API, dc)?;
    // 多角形ごとの頂点の数を読む。
    let mut ns = Vec::new();
    let mut total = 0u32;
    for i in 0..npoly {
        let addr = counts.checked_add(i.checked_mul(4).ok_or(state("数の場所"))?).ok_or(state("数の場所"))?;
        let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(addr), 4).or_unsupported(API, Gdi32Case::UnreadableCount)?;
        let n = u32::from_le_bytes(<[u8; 4]>::try_from(bytes.as_slice()).map_err(|_| unsupported(API, Gdi32Case::UnreadableCount))?);
        if n < 2 {
            return Err(unsupported(API, Gdi32Case::PolygonUnderTwoVertices));
        }
        total = total.checked_add(n).ok_or(unsupported(API, Gdi32Case::TooManyVertices))?;
        ns.push(n);
    }
    let Some(all) = read_points(ctx, API, &target, points, total)? else {
        return Ok(Reply::Return(FALSE));
    };
    // loop に分ける。
    let mut loops: Vec<Vec<(i64, i64)>> = Vec::new();
    let mut at = 0usize;
    for n in &ns {
        let len = usize::try_from(*n).unwrap_or_default();
        loops.push(all.iter().skip(at).take(len).copied().collect());
        at = at.saturating_add(len);
    }
    // 破線は Polygon と同じ規則 — 図形ごとに位相 0 で始まる (多角形をまたぐ連続は未測定)。
    let pen = pen_draw(ctx, API, &target.pixels, &target.dc)?;
    let frame = cosmetic_frame(API, &pen)?;
    let brush = selected_brush(ctx, &target.dc)?;
    let winding = target.dc.attributes.polyfill == 2;
    let pat = pattern(API, brush, &target.pixels, &target.dc.attributes)?;
    let hollow = matches!(brush, Brush::Hollow);
    scan_fill(ctx, &target, &loops, winding, &pat, hollow)?;
    for verts in &loops {
        match frame {
            CosmeticFrame::Dashed => {
                let end = draw_dashed_loop(ctx, &target, verts, &pen)?;
                if let Some(current) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
                    current.attributes.dash = end;
                }
            }
            CosmeticFrame::Solid(color) => draw_loop(ctx, &target, verts, color)?,
            CosmeticFrame::Hollow => {}
        }
    }
    Ok(Reply::Return(TRUE))
}

//! 多角形の走査 — 頂点の列から行ごとの矩形へ。scaled (28.4 などの固定小数点) と
//! 整数 (X11 と同じ Bresenham) の二本立て。区間の演算は `scanline.rs`。
use super::{Bands, coalesce_runs};
use crate::win::division::{ceil_div, floor_div};
use crate::win::gdi32::surface::Area;

/// 走査線の整数の交差 (分子と分母。x = num/den)。
pub(crate) struct Crossing {
    pub(crate) num: i128,
    pub(crate) den: i128,
    pub(crate) updown: i64,
}

/// 交差を対にする (塗りの形で)。
///
/// # 契約
/// - 前: `crossings` は x の昇順
/// - 後: 塗る区間の対。交互なら単に並んで対、巻数なら深さが 0 から入って 0 に戻るまで
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&[Crossing], bool) -> Vec<(&Crossing, &Crossing)>)]
pub(crate) fn pair_crossings(crossings: &[Crossing], winding: bool) -> Vec<(&Crossing, &Crossing)> {
    let mut spans = Vec::new();
    if winding {
        let mut depth: i64 = 0;
        let mut start: Option<&Crossing> = None;
        for c in crossings {
            let was = depth;
            depth = depth.saturating_add(c.updown);
            if was == 0 && depth != 0 {
                start = Some(c);
            } else if was != 0 && depth == 0 && let Some(lo) = start.take() {
                spans.push((lo, c));
            }
        }
    } else {
        let mut iter = crossings.iter();
        while let (Some(lo), Some(hi)) = (iter.next(), iter.next()) {
            spans.push((lo, hi));
        }
    }
    spans
}

/// 多角形の辺。y は上の端から下の端へ正規化してあり、x は走査線ごとに
/// `xt + (y-yt)×dx/dy` (dy は正)。
struct PolyEdge {
    xt: i64,
    yt: i64,
    dx: i64,
    dy: i64,
    bottom: i64,
    updown: i64,
    index: usize,
}

impl PolyEdge {
    /// 行 `y` での交差。
    ///
    /// # 契約
    /// - 前: `yt <= y < bottom`
    /// - 後: この辺と走査線の交差 (x = num/den)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, i64) -> Crossing)]
    fn crossing(&self, y: i64) -> Crossing {
        let dy = i128::from(self.dy);
        let num = i128::from(self.xt).saturating_mul(dy).saturating_add(i128::from(y.saturating_sub(self.yt)).saturating_mul(i128::from(self.dx)));
        Crossing { num, den: dy, updown: self.updown }
    }
}


/// i128 を i64 の両端に潰す。
///
/// # 契約
/// - 後: i64 の範囲に潰した値
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i128) -> i64)]
pub(crate) fn clamp64(v: i128) -> i64 {
    i64::try_from(v.clamp(i128::from(i64::MIN), i128::from(i64::MAX))).unwrap_or(0)
}

/// 多角形の領域の走査線の矩形。整数の x で両端を含まない (guest/gdirgn2.golden。
/// 画素の中心で塗る描画の Polygon とは規則が違う)。
///
/// Active Edge Table を使う: 辺は上の端で入り下の端で抜け、各行では開いている辺だけを
/// 並べる。全ての辺を全ての行で調べ直さない。同じ整数の区間が続く行は、できた時点で
/// 縦に繋げておく (後の走査線の正規化に長い列を渡さない)。
///
/// # 契約
/// - 後: 行ごとの矩形の列 (同じ区間の続く行は縦に繋げたもの) @test(polygon_rows_match_scanline_crossings)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[(i64, i64)], bool) -> Vec<Area>)]
pub(crate) fn polygon_rows(verts: &[(i64, i64)], winding: bool) -> Vec<Area> {
    let ymin = verts.iter().map(|v| v.1).min().unwrap_or(0);
    let ymax = verts.iter().map(|v| v.1).max().unwrap_or(0);
    if ymax <= ymin {
        return Vec::new();
    }
    let mut edges = Vec::new();
    let n = verts.len();
    for i in 0..n {
        let next = if i.saturating_add(1) == n { 0 } else { i.saturating_add(1) };
        let (Some(&(x1, y1)), Some(&(x2, y2))) = (verts.get(i), verts.get(next)) else { continue };
        if y1 == y2 {
            continue;
        }
        let ((xt, yt), (xb, yb)) = if y1 < y2 { ((x1, y1), (x2, y2)) } else { ((x2, y2), (x1, y1)) };
        edges.push(PolyEdge {
            xt,
            yt,
            dx: xb.saturating_sub(xt),
            dy: yb.saturating_sub(yt),
            bottom: yb,
            updown: if y2 > y1 { 1 } else { -1 },
            index: i,
        });
    }
    edges.sort_by_key(|edge| (edge.yt, edge.index));
    let mut next_edge = 0usize;
    let mut active: Vec<&PolyEdge> = Vec::new();
    let mut bands = Bands::default();
    let mut y = ymin;
    while y < ymax {
        active.retain(|edge| edge.bottom > y);
        while let Some(edge) = edges.get(next_edge) {
            if edge.yt > y {
                break;
            }
            active.push(edge);
            next_edge = next_edge.saturating_add(1);
        }
        let mut crossings: Vec<(Crossing, usize)> = active.iter().map(|edge| (edge.crossing(y), edge.index)).collect();
        crossings.sort_by(|(a, ai), (b, bi)| {
            let left = a.num.saturating_mul(b.den);
            let right = b.num.saturating_mul(a.den);
            left.cmp(&right).then_with(|| ai.cmp(bi))
        });
        let ordered: Vec<Crossing> = crossings.into_iter().map(|(crossing, _)| crossing).collect();
        let mut spans = Vec::new();
        for (lo, hi) in pair_crossings(&ordered, winding) {
            // 整数の x で lo より大きく hi より小さい (両端を含まない — guest/gdirgn2.golden の頂点の行)。
            // 左は floor(lo)+1、右は ceil(hi) (排他)。den は正に直してある。
            let left = clamp64(floor_div(lo.num, lo.den).saturating_add(1));
            let right = clamp64(ceil_div(hi.num, hi.den));
            if right > left {
                spans.push((left, right));
            }
        }
        bands.push(y, coalesce_runs(spans));
        y = y.saturating_add(1);
    }
    bands.finish(ymax)
}

/// ceil 後の画素位置の交差 ((x, 向き) の列) を対にして区間にする — 塗りと領域の走査に共通。
/// 厳密な有理数の順ではなく ceil 後の画素位置の順で対を組み、ALTERNATE は偶奇、
/// WINDING は向きの深さが 0 を出て 0 に戻るまで (kikizake rgn.rs fix_polygon_rows — curve-120 群の sliver で確定)。
///
/// # 契約
/// - 前: `xs` は (画素の x, 向き) の列
/// - 拒む: 失敗しない
/// - 後: 重なりを畳んだ区間の列 (呼ぶ側で並べた xs は対に消費する)
/// - 変える: xs
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも、座標はどの値でも (算術するだけ)
#[flux_rs::spec(fn(&mut [(i64, i64)], bool) -> Vec<(i64, i64)>)]
pub(crate) fn pair_sorted_crossings(xs: &mut [(i64, i64)], winding: bool) -> Vec<(i64, i64)> {
    xs.sort_unstable();
    let mut spans: Vec<(i64, i64)> = Vec::new();
    let push_span = |a: i64, b: i64, spans: &mut Vec<(i64, i64)>| {
        if b > a {
            match spans.last_mut() {
                Some(last) if last.1 >= a => last.1 = last.1.max(b),
                _ => spans.push((a, b)),
            }
        }
    };
    if winding {
        let mut depth: i64 = 0;
        let mut from: i64 = 0;
        for &(x, d) in xs.iter() {
            if depth == 0 {
                from = x;
            }
            depth = depth.saturating_add(d);
            if depth == 0 {
                push_span(from, x, &mut spans);
            }
        }
    } else {
        for pair in xs.as_chunks::<2>().0 {
            push_span(pair[0].0, pair[1].0, &mut spans);
        }
    }
    spans
}

/// 2^shift にスケールした頂点の走査 — 走査線は 1 画素ごと (スケールで 2^shift)。
/// PathToRegion は 1/16 精度の頂点を shift 4 で渡す (実機の RGNDATA プローブで確定:
/// 走査線は整数の画素・両端は ceil・右は排他)。
///
/// # 契約
/// - 前: 頂点は 2^shift 倍の整数
/// - 拒む: 失敗しない
/// - 後: 行ごとの矩形の列 (画素の単位、同じ区間の続く行は縦に繋げたもの)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&[(i64, i64)], bool, u32) -> Vec<Area>)]
pub(crate) fn polygon_rows_scaled(verts: &[(i64, i64)], winding: bool, shift: u32) -> Vec<Area> {
    let step: i64 = 1i64 << shift;
    let mut out = Vec::new();
    let ymin = verts.iter().map(|v| v.1).min().unwrap_or(0);
    let ymax = verts.iter().map(|v| v.1).max().unwrap_or(0);
    if ymax <= ymin {
        return Vec::new();
    }
    let mut edges = Vec::new();
    let n = verts.len();
    for i in 0..n {
        let next = if i.saturating_add(1) == n { 0 } else { i.saturating_add(1) };
        let (Some(&(x1, y1)), Some(&(x2, y2))) = (verts.get(i), verts.get(next)) else { continue };
        if y1 == y2 {
            continue;
        }
        let ((xt, yt), (xb, yb)) = if y1 < y2 { ((x1, y1), (x2, y2)) } else { ((x2, y2), (x1, y1)) };
        edges.push(PolyEdge {
            xt,
            yt,
            dx: xb.saturating_sub(xt),
            dy: yb.saturating_sub(yt),
            bottom: yb,
            updown: if y2 > y1 { 1 } else { -1 },
            index: i,
        });
    }
    edges.sort_by_key(|edge| (edge.yt, edge.index));
    let mut next_edge = 0usize;
    let mut active: Vec<&PolyEdge> = Vec::new();
    let mut open: Vec<(i64, i64, i64)> = Vec::new();
    // 最初の走査線は ymin を含む最小のグリッド (ymin ちょうどならそれ自身)
    let mut y = ymin;
    let rem = y.checked_rem(step).unwrap_or(0);
    if rem != 0 {
        y = y.saturating_add(if rem < 0 { rem.wrapping_neg() } else { step.wrapping_sub(rem) });
    }
    while y < ymax {
        active.retain(|edge| edge.bottom > y);
        // 走査線に終わる辺 (bottom <= y) は active にしない — 半開区間 [yt, bottom)
        // (kikizake rgn.rs fix_polygon_rows の `y0 <= yc < y1` — curve-120 の sliver で確定:
        // 頂点で終わる辺が重なって交差が倍になると対が潰れて領域が空になる)
        while let Some(edge) = edges.get(next_edge) {
            if edge.yt > y {
                break;
            }
            if edge.bottom > y {
                active.push(edge);
            }
            next_edge = next_edge.saturating_add(1);
        }
        // 交差は先に画素に ceil してから対を組む — 厳密な有理数の順ではなく
        // ceil 後の画素位置の順で、同じ画素では辺の向き (下りが後) で並べる
        // (kikizake rgn.rs fix_polygon_rows — curve-120 群の sliver で確定)
        let scale128 = i128::from(step);
        let mut xs: Vec<(i64, i64)> = active
            .iter()
            .map(|edge| {
                let crossing = edge.crossing(y);
                let pixel = clamp64(ceil_div(crossing.num, crossing.den.saturating_mul(scale128)));
                (pixel, edge.updown)
            })
            .collect();
        let ydev = y.checked_div(step).unwrap_or(0);
        let spans_dev = pair_sorted_crossings(&mut xs, winding);
        let same = open.len() == spans_dev.len() && open.iter().zip(spans_dev.iter()).all(|(&(ol, or_, _), &(rl, rr))| (ol, or_) == (rl, rr));
        if !same {
            for (l, r, top) in std::mem::take(&mut open) {
                out.push(Area { left: l, top, right: r, bottom: ydev });
            }
            for (l, r) in spans_dev {
                open.push((l, r, ydev));
            }
        }
        y = y.saturating_add(step);
    }
    let bottom = clamp64(ceil_div(i128::from(ymax), i128::from(step)));
    for (l, r, top) in std::mem::take(&mut open) {
        out.push(Area { left: l, top, right: r, bottom });
    }
    out
}
/// 整数の頂点の多角形の走査 (全ての図を一緒に) — X11 の走査変換と同じ整数 Bresenham。
/// 各行は辺の今の x を左含み・右排他で対にし、行を進めるたびに辺を step する。
/// バケツと有効表への挿入は「同じ x なら後から来た辺が先」— この順が頂点の突き合わせる
/// 行の区間に効く (kikizake path curve-120 群の sliver で確定)。
///
/// # 契約
/// - 前: 頂点は画素の整数。各図は閉じて扱う
/// - 拒む: 失敗しない
/// - 後: 行ごとの矩形の列 (同じ区間の続く行は縦に繋げたもの)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&[Vec<(i64, i64)>], bool) -> Vec<Area>)]
pub(crate) fn polygon_rows_integer(figures: &[Vec<(i64, i64)>], winding: bool) -> Vec<Area> {
    let mut table: Vec<(i64, crate::win::gdi32::draw::ScanEdge)> = Vec::new();
    for figure in figures.iter().filter(|f| f.len() >= 2) {
        let n = figure.len();
        for i in 0..n {
            let prev = figure.get(i.wrapping_add(n).wrapping_sub(1).checked_rem(n).unwrap_or(0)).copied().unwrap_or((0, 0));
            let cur = figure.get(i).copied().unwrap_or((0, 0));
            if prev.1 == cur.1 {
                continue;
            }
            let (top, bottom, down) = if prev.1 > cur.1 { (cur, prev, false) } else { (prev, cur, true) };
            table.push((top.1, crate::win::gdi32::draw::ScanEdge::new(top, bottom, down)));
        }
    }
    if table.is_empty() {
        return Vec::new();
    }
    let ymin = table.iter().map(|e| e.0).min().unwrap_or(0);
    let ymax = table.iter().map(|e| e.1.ymax.saturating_add(1)).max().unwrap_or(0);
    // 走査線ごとのバケツ — 同じ x なら後に挿したものが先に来る
    let mut buckets: std::collections::BTreeMap<i64, Vec<crate::win::gdi32::draw::ScanEdge>> = std::collections::BTreeMap::new();
    for (y, edge) in table {
        let bucket = buckets.entry(y).or_default();
        crate::win::gdi32::draw::insert_scan_edge(bucket, edge);
    }
    let mut active: Vec<crate::win::gdi32::draw::ScanEdge> = Vec::new();
    let mut out: Vec<Area> = Vec::new();
    let mut open: Vec<(i64, i64, i64)> = Vec::new();
    let mut y = ymin;
    while y < ymax {
        if let Some(bucket) = buckets.remove(&y) {
            for edge in bucket {
                crate::win::gdi32::draw::insert_scan_edge(&mut active, edge);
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
                        if let Some(s) = start.take() {
                            spans.push((s, edge.x));
                        }
                    }
                    _ => {}
                }
            }
        } else {
            for pair in active.chunks(2) {
                if let [a, b] = pair {
                    spans.push((a.x, b.x));
                }
            }
        }
        // 区間の正規化 — 空を落とし、並べて接するものを繋げる
        crate::win::gdi32::draw::normalize_spans(&mut spans);
        let merged = spans;
        let same = open.len() == merged.len() && open.iter().zip(merged.iter()).all(|(&(ol, or_, _), &(rl, rr))| (ol, or_) == (rl, rr));
        if !same {
            for (l, r, top) in std::mem::take(&mut open) {
                out.push(Area { left: l, top, right: r, bottom: y });
            }
            for (l, r) in merged {
                open.push((l, r, y));
            }
        }
        // 行を進める — 終わる辺を落として残りを step し、x の順を安定に保つ
        let mut kept: Vec<crate::win::gdi32::draw::ScanEdge> = Vec::new();
        for mut edge in std::mem::take(&mut active) {
            if edge.ymax == y {
                continue;
            }
            edge.step();
            kept.push(edge);
        }
        active = kept;
        let mut i = 1usize;
        while i < active.len() {
            let mut j = i;
            while j > 0 && active.get(j.wrapping_sub(1)).map_or(0, |e| e.x) > active.get(j).map_or(0, |e| e.x) {
                active.swap(j.wrapping_sub(1), j);
                j = j.wrapping_sub(1);
            }
            i = i.saturating_add(1);
        }
        y = y.saturating_add(1);
    }
    for (l, r, top) in std::mem::take(&mut open) {
        out.push(Area { left: l, top, right: r, bottom: ymax });
    }
    out
}

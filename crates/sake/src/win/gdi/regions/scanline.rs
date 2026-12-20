//! 領域の走査線の分解と区間の演算。
//!
//! `regions.rs` の API の本体から分け、矩形の帯と多角形の active edge の計算量を
//! ここで閉じる。

use sake_cpu::integer::saturating_i64_from_i128;

use crate::win::gdi::surface::{Area, Region};

/// CombineRgn のモード。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    /// 重なり (RGN_AND)。
    And,
    /// 和 (RGN_OR)。
    Or,
    /// 対称差 (RGN_XOR)。
    Xor,
    /// 差 (RGN_DIFF)。
    Diff,
    /// 複写 (RGN_COPY)。
    Copy,
}

impl Mode {
    /// 番号から。測っていない番号なら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: なし
    /// - 後: 1 は And、2 は Or、3 は Xor、4 は Diff、5 は Copy
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(crate) fn of(mode: u32) -> Option<Mode> {
        match mode {
            1 => Some(Mode::And),
            2 => Some(Mode::Or),
            3 => Some(Mode::Xor),
            4 => Some(Mode::Diff),
            5 => Some(Mode::Copy),
            _ => None,
        }
    }
}

/// 左の昇順に並んだ区間の列を、重なりか接するものを併合した区間の列にする。
///
/// # 契約
/// - 前: `runs` は左の昇順
/// - 後: 同じ点の組を持つ、左の昇順で重ならず接もしない区間の組
/// - 変える: なし
/// - 失敗: 何も変えない
fn coalesce_runs(runs: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    let mut merged: Vec<(i64, i64)> = Vec::with_capacity(runs.len());
    for (l, r) in runs {
        if r <= l {
            continue;
        }
        match merged.last_mut() {
            Some(&mut (_, ref mut mr)) if l <= *mr => *mr = (*mr).max(r),
            _ => merged.push((l, r)),
        }
    }
    merged
}

/// 和。二つの並んだ区間列を一度だけ前へ読む (線形マージ)。
///
/// # 契約
/// - 前: `a`・`b` は左の昇順で重ならない
/// - 後: 和の、左の昇順で重ならない区間の組
/// - 変える: なし
/// - 失敗: 何も変えない
fn or_runs(a: &[(i64, i64)], b: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut runs = Vec::with_capacity(a.len().saturating_add(b.len()));
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() || j < b.len() {
        let take_a = match (a.get(i), b.get(j)) {
            (Some(&(al, _)), Some(&(bl, _))) => al <= bl,
            (Some(_), None) => true,
            _ => false,
        };
        let run = if take_a {
            i = i.saturating_add(1);
            a.get(i.saturating_sub(1)).copied()
        } else {
            j = j.saturating_add(1);
            b.get(j.saturating_sub(1)).copied()
        };
        if let Some((l, r)) = run {
            runs.push((l, r));
        }
    }
    coalesce_runs(runs)
}

/// 重なり。二つのカーソルを、終わりの早い側から前へ進める。
///
/// # 契約
/// - 前: `a`・`b` は左の昇順で重ならない
/// - 後: 重なりの、左の昇順で重ならない区間の組
/// - 変える: なし
/// - 失敗: 何も変えない
fn and_runs(a: &[(i64, i64)], b: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while let (Some(&(al, ar)), Some(&(bl, br))) = (a.get(i), b.get(j)) {
        if ar <= bl {
            i = i.saturating_add(1);
        } else if br <= al {
            j = j.saturating_add(1);
        } else {
            let (l, r) = (al.max(bl), ar.min(br));
            if r > l {
                out.push((l, r));
            }
            if ar <= br { i = i.saturating_add(1); } else { j = j.saturating_add(1); }
        }
    }
    out
}

/// 差。`b` の区間は `a` を左から右へ追い越さないので、両方の列を一度だけ読む。
///
/// # 契約
/// - 前: `a`・`b` は左の昇順で重ならない
/// - 後: 差の、左の昇順で重ならない区間の組
/// - 変える: なし
/// - 失敗: 何も変えない
fn diff_runs(a: &[(i64, i64)], b: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    let mut j = 0usize;
    for &(al, ar) in a {
        let mut left = al;
        while j < b.len() && b.get(j).map_or(0, |run| run.1) <= left {
            j = j.saturating_add(1);
        }
        while let Some(&(bl, br)) = b.get(j) {
            if bl >= ar {
                break;
            }
            if left < bl {
                out.push((left, bl));
            }
            left = left.max(br);
            if left >= ar {
                break;
            }
            if br < ar {
                j = j.saturating_add(1);
            } else {
                break;
            }
        }
        if left < ar {
            out.push((left, ar));
        }
    }
    out
}

/// 区間の組同士の演算。両方とも左の昇順で重ならないものとする。いずれも二つのカーソルが
/// 右へ進むだけの線形マージで、二重ループや追加ごとの再整列をしない。
///
/// # 契約
/// - 前: `a`・`b` は左の昇順で重ならない
/// - 後: モードの演算の結果の、左の昇順で重ならない区間の組 @test(scanline_combination_matches_point_sets)
/// - 変える: なし
/// - 失敗: 何も変えない
fn combine_runs(a: &[(i64, i64)], b: &[(i64, i64)], mode: Mode) -> Vec<(i64, i64)> {
    match mode {
        Mode::Copy => a.to_vec(),
        Mode::Or => or_runs(a, b),
        Mode::And => and_runs(a, b),
        Mode::Diff => diff_runs(a, b),
        Mode::Xor => or_runs(&diff_runs(a, b), &diff_runs(b, a)),
    }
}

/// 一つの入力の矩形を、上へ進む走査線に合わせて active に保つ器。
///
/// 矩形は上の辺の順に一度だけ読み、帯ごとに全矩形を調べ直さない。active な x の区間は
/// 帯ごとに一度だけ併合する。
struct BandCursor<'a> {
    /// 上の辺の順の矩形。
    rects: Vec<&'a Area>,
    /// まだ入れていない最初の矩形。
    next: usize,
    /// 開いている区間 (left, right, bottom)。
    active: Vec<(i64, i64, i64)>,
}

impl<'a> BandCursor<'a> {
    /// # 契約
    /// - 前: なし
    /// - 後: 空でない矩形を上の辺の順に持つ器
    /// - 変える: なし
    /// - 失敗: 何も変えない
    fn new(rects: &'a [Area]) -> BandCursor<'a> {
        let mut rects: Vec<&Area> = rects.iter().filter(|rect| rect.right > rect.left && rect.bottom > rect.top).collect();
        rects.sort_by_key(|rect| (rect.top, rect.bottom, rect.left, rect.right));
        BandCursor { rects, next: 0, active: Vec::new() }
    }

    /// 行 `y` から始まる帯の x の区間の組。
    ///
    /// # 契約
    /// - 前: `y` は前の呼び出し以降だけ進む
    /// - 後: その帯を覆う矩形の x の区間を併合した、左の昇順で重ならない区間の組
    /// - 変える: self.next, self.active
    /// - 失敗: 何も変えない
    fn runs(&mut self, y: i64) -> Vec<(i64, i64)> {
        self.active.retain(|&(_, _, bottom)| bottom > y);
        while let Some(rect) = self.rects.get(self.next).copied() {
            if rect.top > y {
                break;
            }
            if rect.bottom > y {
                self.active.push((rect.left, rect.right, rect.bottom));
            }
            self.next = self.next.saturating_add(1);
        }
        let mut runs: Vec<(i64, i64)> = self.active.iter().map(|&(left, right, _)| (left, right)).collect();
        runs.sort_unstable();
        coalesce_runs(runs)
    }
}

/// 走査線の分解で正規の形に組み合わせる。
///
/// 全ての矩形の上下の辺の位置で帯に分け、帯ごとにモードの演算をし、同じ区間の並びが続く帯は縦に
/// 繋げる。矩形は上から下へ、同じ上なら左から右へ (guest/gdirgn.golden の GetRegionData の並び)。
///
/// # 契約
/// - 前: なし
/// - 後: 演算の結果の領域を、互いに重ならない正規の並びの矩形で持つ
/// - 変える: なし
/// - 失敗: 何も変えない
pub(crate) fn combine_scanline(a: &[Area], b: &[Area], mode: Mode) -> Region {
    let mut ys: Vec<i64> = a.iter().chain(b.iter()).flat_map(|rect| [rect.top, rect.bottom]).collect();
    ys.sort_unstable();
    ys.dedup();
    let mut bands = Bands::default();
    let mut ca = BandCursor::new(a);
    let mut cb = BandCursor::new(b);
    for pair in ys.windows(2) {
        let (y0, y1) = match pair {
            [y0, y1] => (*y0, *y1),
            _ => continue,
        };
        if y1 <= y0 {
            continue;
        }
        let runs = combine_runs(&ca.runs(y0), &cb.runs(y0), mode);
        bands.push(y0, runs);
    }
    Region::of_sorted(bands.finish(ys.last().copied().unwrap_or(0)))
}

/// y の昇順で渡す。区間列が同じ間は一つの帯にまとめる。
#[derive(Default)]
struct Bands {
    top: i64,
    runs: Vec<(i64, i64)>,
    areas: Vec<Area>,
}

impl Bands {
    /// # 契約
    /// - 前: 行は昇順、各行の区間は左から重ならず並ぶ
    /// - 後: 区間の列が変わる行で直前の帯を閉じ、新しい帯を始める
    /// - 変える: self.areas, self.runs, self.top
    fn push(&mut self, y: i64, runs: Vec<(i64, i64)>) {
        if self.runs != runs {
            self.close(y);
            self.runs = runs;
        }
    }

    /// # 契約
    /// - 前: 行は昇順、各行の区間は左から重ならず並ぶ
    /// - 後: 直前の帯を矩形にして出力に加える
    /// - 変える: self.areas, self.runs, self.top
    fn close(&mut self, bottom: i64) {
        for (left, right) in self.runs.drain(..) {
            self.areas.push(Area { left, top: self.top, right, bottom });
        }
        self.top = bottom;
    }

    /// # 契約
    /// - 前: 行は昇順、各行の区間は左から重ならず並ぶ
    /// - 後: 最後の帯まで閉じた順の矩形の列を返す
    /// - 変える: なし
    fn finish(mut self, bottom: i64) -> Vec<Area> {
        self.close(bottom);
        self.areas
    }
}

/// 走査線の整数の交差 (分子と分母。x = num/den)。
struct Crossing {
    num: i128,
    den: i128,
    updown: i64,
}

/// 交差を対にする (塗りの形で)。
///
/// # 契約
/// - 前: `crossings` は x の昇順
/// - 後: 塗る区間の対。交互なら単に並んで対、巻数なら深さが 0 から入って 0 に戻るまで
/// - 変える: なし
/// - 失敗: 何も変えない
fn pair_crossings(crossings: &[Crossing], winding: bool) -> Vec<(&Crossing, &Crossing)> {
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
    fn crossing(&self, y: i64) -> Crossing {
        let dy = i128::from(self.dy);
        let num = i128::from(self.xt).saturating_mul(dy).saturating_add(i128::from(y.saturating_sub(self.yt)).saturating_mul(i128::from(self.dx)));
        Crossing { num, den: dy, updown: self.updown }
    }
}

/// 床への除算 (b は正)。
///
/// # 契約
/// - 前: b は正
/// - 後: a ÷ b の床
/// - 変える: なし
/// - 失敗: 何も変えない
fn floor_div128(a: i128, b: i128) -> i128 {
    let q = a.checked_div(b).unwrap_or(0);
    if a.checked_rem(b).unwrap_or(0) != 0 && ((a < 0) != (b < 0)) { q.saturating_sub(1) } else { q }
}

/// i128 を i64 の両端に潰す。
///
/// # 契約
/// - 前: なし
/// - 後: i64 の範囲に潰した値
/// - 変える: なし
/// - 失敗: 何も変えない
fn clamp64(v: i128) -> i64 {
    saturating_i64_from_i128(v)
}

/// 多角形の領域の走査線の矩形。整数の x で両端を含まない (guest/gdirgn2.golden。
/// 画素の中心で塗る描画の Polygon とは規則が違う)。
///
/// Active Edge Table を使う: 辺は上の端で入り下の端で抜け、各行では開いている辺だけを
/// 並べる。全ての辺を全ての行で調べ直さない。同じ整数の区間が続く行は、できた時点で
/// 縦に繋げておく (後の走査線の正規化に長い列を渡さない)。
///
/// # 契約
/// - 前: なし
/// - 後: 行ごとの矩形の列 (同じ区間の続く行は縦に繋げたもの) @test(polygon_rows_match_scanline_crossings)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(crate) fn polygon_rows(verts: &[(i64, i64)], winding: bool) -> Vec<Area> {
    polygon_rows_scaled(verts, winding, 0)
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
                let pixel = clamp64(ceil_div_scaled(crossing.num, crossing.den.saturating_mul(scale128)));
                (pixel, edge.updown)
            })
            .collect();
        xs.sort();
        let ydev = y.checked_div(step).unwrap_or(0);
        let mut spans_dev: Vec<(i64, i64)> = Vec::new();
        let push_span = |a: i64, b: i64, spans_dev: &mut Vec<(i64, i64)>| {
            if b > a {
                match spans_dev.last_mut() {
                    Some(last) if last.1 >= a => last.1 = last.1.max(b),
                    _ => spans_dev.push((a, b)),
                }
            }
        };
        if winding {
            let mut depth: i64 = 0;
            let mut from: i64 = 0;
            for &(x, d) in &xs {
                if depth == 0 {
                    from = x;
                }
                depth = depth.saturating_add(d);
                if depth == 0 {
                    push_span(from, x, &mut spans_dev);
                }
            }
        } else {
            for pair in xs.as_chunks::<2>().0 {
                push_span(pair[0].0, pair[1].0, &mut spans_dev);
            }
        }
        let same = open.len() == spans_dev.len() && open.iter().zip(spans_dev.iter()).all(|(&(ol, or_, _), &(rl, rr))| (ol, or_) == (rl, rr));
        if !same {
            for (l, r, top) in open.drain(..) {
                out.push(Area { left: l, top, right: r, bottom: ydev });
            }
            for (l, r) in spans_dev {
                open.push((l, r, ydev));
            }
        }
        y = y.saturating_add(step);
    }
    let bottom = clamp64(ceil_div_scaled(i128::from(ymax), i128::from(step)));
    for (l, r, top) in open.drain(..) {
        out.push(Area { left: l, top, right: r, bottom });
    }
    out
}

/// スケールした x を画素に切り上げる — ceil(v / scale) (scale は正)。
///
/// # 契約
/// - 前: scale は正
/// - 後: ceil(v/scale)
/// - 変える: なし
/// - 失敗: 何も変えない
fn ceil_div_scaled(v: i128, scale: i128) -> i128 {
    floor_div128(v.saturating_add(scale).saturating_sub(1), scale)
}

/// 整数の頂点の走査の辺 — X11 式の整数 Bresenham で行ごとの x を進める
/// (kikizake rgn.rs のモデルの移植 — GDI.RGN.POLYSCAN で実機測定済み)。
/// 頂点が全部整数の画素なら、領域も塗りも厳密な有理数の交差ではなくこの進め方を使う。
struct IntEdge {
    ymax: i64,
    x: i64,
    m: i64,
    m1: i64,
    incr1: i64,
    incr2: i64,
    d: i64,
    down: bool,
}

impl IntEdge {
    /// 上の端から下の端までの辺を組み立てる。down は多角形の順で下へ向かうなら真。
    ///
    /// # 契約
    /// - 前: top.y < bottom.y
    /// - 後: 走査の初期状態 (x は上の端の x)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    fn new(top: (i64, i64), bottom: (i64, i64), down: bool) -> IntEdge {
        let dy = bottom.1.saturating_sub(top.1);
        let dx = bottom.0.saturating_sub(top.0);
        // C と同じく零への切り捨て (負の dx で端数が出ると 1 違う)
        let m = dx.checked_div(dy).unwrap_or(0);
        let (m1, incr1, incr2, d) = if dx < 0 {
            let m1 = m.saturating_sub(1);
            (
                m1,
                dx.saturating_neg().saturating_mul(2).saturating_add(dy.saturating_mul(2).saturating_mul(m1)),
                dx.saturating_neg().saturating_mul(2).saturating_add(dy.saturating_mul(2).saturating_mul(m)),
                m.saturating_mul(2).saturating_mul(dy).saturating_sub(dx.saturating_mul(2)).saturating_sub(dy.saturating_mul(2)),
            )
        } else {
            let m1 = m.saturating_add(1);
            (
                m1,
                dx.saturating_mul(2).saturating_sub(dy.saturating_mul(2).saturating_mul(m1)),
                dx.saturating_mul(2).saturating_sub(dy.saturating_mul(2).saturating_mul(m)),
                m.saturating_mul(2).saturating_mul(dy).saturating_neg().saturating_add(dx.saturating_mul(2)),
            )
        };
        IntEdge { ymax: bottom.1.saturating_sub(1), x: top.0, m, m1, incr1, incr2, d, down }
    }

    /// 次の走査線に進む — 誤差の符号で m か m1 だけ x が進む。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 失敗しない
    /// - 後: x と d が一行進む
    /// - 変える: self.x, self.d
    /// - 失敗: 何も変えない
    fn step(&mut self) {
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
pub(crate) fn polygon_rows_integer(figures: &[Vec<(i64, i64)>], winding: bool) -> Vec<Area> {
    let mut table: Vec<(i64, IntEdge)> = Vec::new();
    for figure in figures.iter().filter(|f| f.len() >= 2) {
        let n = figure.len();
        for i in 0..n {
            let prev = figure.get(i.wrapping_add(n).wrapping_sub(1).checked_rem(n).unwrap_or(0)).copied().unwrap_or((0, 0));
            let cur = figure.get(i).copied().unwrap_or((0, 0));
            if prev.1 == cur.1 {
                continue;
            }
            let (top, bottom, down) = if prev.1 > cur.1 { (cur, prev, false) } else { (prev, cur, true) };
            table.push((top.1, IntEdge::new(top, bottom, down)));
        }
    }
    if table.is_empty() {
        return Vec::new();
    }
    let ymin = table.iter().map(|e| e.0).min().unwrap_or(0);
    let ymax = table.iter().map(|e| e.1.ymax.saturating_add(1)).max().unwrap_or(0);
    // 走査線ごとのバケツ — 同じ x なら後に挿したものが先に来る
    let mut buckets: std::collections::BTreeMap<i64, Vec<IntEdge>> = std::collections::BTreeMap::new();
    for (y, edge) in table {
        let bucket = buckets.entry(y).or_default();
        let at = bucket.iter().position(|o| o.x >= edge.x).unwrap_or(bucket.len());
        bucket.insert(at, edge);
    }
    let mut active: Vec<IntEdge> = Vec::new();
    let mut out: Vec<Area> = Vec::new();
    let mut open: Vec<(i64, i64, i64)> = Vec::new();
    let mut y = ymin;
    while y < ymax {
        if let Some(bucket) = buckets.remove(&y) {
            for edge in bucket {
                let at = active.iter().position(|o| o.x >= edge.x).unwrap_or(active.len());
                active.insert(at, edge);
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
        spans.retain(|&(l, r)| l < r);
        spans.sort();
        let mut merged: Vec<(i64, i64)> = Vec::new();
        for (l, r) in spans {
            match merged.last_mut() {
                Some(last) if l <= last.1 => last.1 = last.1.max(r),
                _ => merged.push((l, r)),
            }
        }
        let same = open.len() == merged.len() && open.iter().zip(merged.iter()).all(|(&(ol, or_, _), &(rl, rr))| (ol, or_) == (rl, rr));
        if !same {
            for (l, r, top) in open.drain(..) {
                out.push(Area { left: l, top, right: r, bottom: y });
            }
            for (l, r) in merged {
                open.push((l, r, y));
            }
        }
        // 行を進める — 終わる辺を落として残りを step し、x の順を安定に保つ
        let mut kept: Vec<IntEdge> = Vec::new();
        for mut edge in active.drain(..) {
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
            while j > 0 && active.get(j.wrapping_sub(1)).map(|e| e.x).unwrap_or(0) > active.get(j).map(|e| e.x).unwrap_or(0) {
                active.swap(j.wrapping_sub(1), j);
                j = j.wrapping_sub(1);
            }
            i = i.saturating_add(1);
        }
        y = y.saturating_add(1);
    }
    for (l, r, top) in open.drain(..) {
        out.push(Area { left: l, top, right: r, bottom: ymax });
    }
    out
}

#[cfg(test)]
mod tests;

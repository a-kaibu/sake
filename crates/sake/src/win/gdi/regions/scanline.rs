//! 領域の走査線の分解と区間の演算。
//!
//! `regions.rs` の API の本体から分け、矩形の帯と多角形の active edge の計算量を
//! ここで閉じる。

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
        y = y.saturating_add(if rem < 0 { -rem } else { step - rem });
    }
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
            // 左は ceil(lo)、右は ceil(hi) (排他) — 交差の有理数をスケールのまま ceil する。
            // den は正に直してある。画素への換算はあとの ceil_div_scaled が一度だけ行う。
            let left = floor_div128(lo.num.saturating_add(lo.den).saturating_sub(1), lo.den);
            let right = floor_div128(hi.num.saturating_add(hi.den).saturating_sub(1), hi.den);
            if right > left {
                spans.push((left, right));
            }
        }
        // 行は画素の単位 — y は step の倍数なので割り切れる。区間の両端は 2^shift で ceil
        let ydev = y.checked_div(step).unwrap_or(0);
        let scale = i128::from(step);
        let mut spans_dev = Vec::new();
        for (l, r) in spans {
            let ld = clamp64(ceil_div_scaled(l, scale));
            let rd = clamp64(ceil_div_scaled(r, scale));
            if rd > ld {
                spans_dev.push((ld, rd));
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


#[cfg(test)]
mod tests;

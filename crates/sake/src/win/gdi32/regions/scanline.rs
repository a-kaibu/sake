//! 領域の走査線の分解と区間の演算。
//!
//! `regions.rs` の API の本体から分け、矩形の帯と多角形の active edge の計算量を
//! ここで閉じる。
use crate::win::gdi32::surface::{Area, Region};

mod polygon;
pub(crate) use polygon::{pair_sorted_crossings, polygon_rows, polygon_rows_integer, polygon_rows_scaled};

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
    /// - 拒む: なし
    /// - 後: 1 は And、2 は Or、3 は Xor、4 は Diff、5 は Copy
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u32) -> Option<Mode>)]
    pub(crate) const fn of(mode: u32) -> Option<Self> {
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(Vec<(i64, i64)>) -> Vec<(i64, i64)>)]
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[(i64, i64)], &[(i64, i64)]) -> Vec<(i64, i64)>)]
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[(i64, i64)], &[(i64, i64)]) -> Vec<(i64, i64)>)]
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[(i64, i64)], &[(i64, i64)]) -> Vec<(i64, i64)>)]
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[(i64, i64)], &[(i64, i64)], Mode) -> Vec<(i64, i64)>)]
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
    /// - 後: 空でない矩形を上の辺の順に持つ器
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&[Area]) -> BandCursor)]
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
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self, i64) -> Vec<(i64, i64)>)]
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
/// - 後: 演算の結果の領域を、互いに重ならない正規の並びの矩形で持つ
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&[Area], &[Area], Mode) -> Region)]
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
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self, i64, Vec<(i64, i64)>))]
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
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, i64))]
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
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(Self, i64) -> Vec<Area>)]
    fn finish(mut self, bottom: i64) -> Vec<Area> {
        self.close(bottom);
        self.areas
    }
}


#[cfg(test)]
mod tests;

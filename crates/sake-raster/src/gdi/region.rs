//! 領域: 走査線の分解で正規に持つ矩形の組と、その演算。
//!
//! 全ての矩形の上下の辺の位置で帯に分け、帯の中では x の区間を重なりも接しも無いように並べ、同じ区間の続く帯は縦に繋げる。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::{Rows, normalized};
use crate::geom::Rect;

/// 装置の座標の矩形 (右と下は含まない)。
pub type Area = Rect<i64>;

/// 互いに重ならない空でない矩形の組 (更新の領域と描く範囲)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
#[save(transparent, valid = Region::apart)]
pub struct Region(Vec<Area>);

impl Region {
    /// 矩形が、どれも空でなく、互いに重ならないか。
    fn apart(&self) -> bool {
        self.0.iter().enumerate().all(|(at, area)| !area.is_empty() && self.0.iter().skip(at.saturating_add(1)).all(|other| area.overlap(*other).is_none()))
    }

    /// 一つの矩形の領域 (空なら空の領域)。
    ///
    /// # 契約
    /// - 後: 空なら空の領域、そうでなければその矩形だけの領域 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn rect(area: Area) -> Region {
        Region(if area.is_empty() { Vec::new() } else { vec![area] })
    }

    /// 矩形 (互いに重ならない)。
    ///
    /// # 契約
    /// - 後: 互いに重ならない矩形の列 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn areas(&self) -> &[Area] {
        &self.0
    }

    /// 空か。
    ///
    /// # 契約
    /// - 後: 含む点が無ければ真 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `area` を足す (既にある部分は足さない)。
    ///
    /// # 契約
    /// - 後: 前の点と `area` の点の和を、互いに重ならない矩形で持つ @test(regions_hold_exactly_their_points)
    /// - 変える: self
    pub fn add(&mut self, area: Area) {
        let mut pieces = Region::rect(area).0;
        for existing in &self.0 {
            pieces = pieces.into_iter().flat_map(|piece| piece.subtract(*existing)).collect();
        }
        self.0.extend(pieces);
    }

    /// `area` を除く。
    ///
    /// # 契約
    /// - 後: 前の点のうち `area` に含まれない点を、互いに重ならない矩形で持つ @test(regions_hold_exactly_their_points) @kani(gdi_region_remove)
    /// - 変える: self
    pub fn remove(&mut self, area: Area) {
        self.0 = self.0.iter().flat_map(|part| part.subtract(area)).collect();
    }

    /// `area` との重なり。
    ///
    /// # 契約
    /// - 後: 領域と `area` の両方に含まれる点の領域 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn intersect(&self, area: Area) -> Region {
        Region(self.0.iter().map(|part| part.intersect(area)).filter(|part| !part.is_empty()).collect())
    }

    /// `area` を除いた残り。
    ///
    /// # 契約
    /// - 後: 領域に含まれ `area` に含まれない点の領域 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn without(&self, area: Area) -> Region {
        Region(self.0.iter().flat_map(|part| part.subtract(area)).collect())
    }

    /// 二つの領域の重なり。
    ///
    /// # 契約
    /// - 後: 二つの領域の両方に含まれる点の領域 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn intersect_region(&self, other: &Region) -> Region {
        Region(other.0.iter().flat_map(|area| self.intersect(*area).0).collect())
    }

    /// 囲む矩形。空なら `None`。
    ///
    /// # 契約
    /// - 拒む: 空の領域 (矩形が無い) なら `None` @test(regions_hold_exactly_their_points)
    /// - 後: 全ての矩形を囲む最も小さい矩形 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn bounds(&self) -> Option<Area> {
        let first = *self.0.first()?;
        Some(self.0.iter().fold(first, |all, area| Area {
            left: all.left.min(area.left),
            top: all.top.min(area.top),
            right: all.right.max(area.right),
            bottom: all.bottom.max(area.bottom),
        }))
    }

    /// 点を含むか。
    ///
    /// # 契約
    /// - 後: どれかの矩形が点を含めば真 @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn contains(&self, x: i64, y: i64) -> bool {
        self.0.iter().any(|area| area.contains(x, y))
    }

    /// RectInRegion・RectVisible の照会は、幅や高さが 0 でも辺が内部に入れば真。
    /// 空の矩形を捨てる描画用の intersect とは区別する (kikizake query-12・clip-26)。
    #[must_use]
    pub fn overlaps_rect(&self, rect: Area) -> bool {
        self.0.iter().any(|a| a.left < rect.right && rect.left < a.right && a.top < rect.bottom && rect.top < a.bottom)
    }

    /// 行ごとの区間 (行は上から下へ) の領域。
    ///
    /// # 契約
    /// - 後: 区間の点の領域。同じ区間の続く行は一つの矩形 @test(rows_become_the_normal_form)
    #[must_use]
    pub fn of_rows(rows: &Rows) -> Region {
        let mut bands = Bands::default();
        let mut below = i64::MIN;
        for (y, spans) in rows {
            if *y != below {
                bands.push(below, Vec::new());
            }
            bands.push(*y, spans.clone());
            below = y.saturating_add(1);
        }
        Region::of_sorted(bands.finish(below))
    }

    /// 正規に並んだ矩形からそのまま作る (領域の演算の結果用)。
    fn of_sorted(areas: Vec<Area>) -> Region {
        Region(areas.into_iter().filter(|area| !area.is_empty()).collect())
    }

    /// ずらした領域。
    ///
    /// # 契約
    /// - 後: 全ての矩形を dx・dy だけずらした領域 @test(regions_hold_exactly_their_points)
    /// - 変える: なし
    /// - 失敗: 何も変えない @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn offset(&self, dx: i64, dy: i64) -> Region {
        Region(self.0.iter().map(|area| area.shift(dx, dy)).collect())
    }
}

/// 領域のオブジェクトと DC の clip が持つ領域。GDI の囲む矩形は、最後の矩形より下まで届くことがある (kikizake の GDI.RGN.LOOSE)。
/// 演算の結果 (`From<Region>`) では届かない。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Held {
    #[save(1)]
    points: Region,
    /// 囲む矩形の下端が届く行。
    #[save(2)]
    low: Option<i64>,
}

impl From<Region> for Held {
    fn from(points: Region) -> Held {
        Held { points, low: None }
    }
}

impl Held {
    /// 囲む矩形の下端が、少なくとも `low` の行まで届く領域。
    #[must_use]
    pub const fn reaching(points: Region, low: i64) -> Held {
        Held { points, low: Some(low) }
    }

    /// 点の領域。
    #[must_use]
    pub const fn points(&self) -> &Region {
        &self.points
    }

    /// GetRgnBox の矩形。空なら `None`。
    ///
    /// # 契約
    /// - 後: 点を囲む最も小さい矩形の、下端を届く行まで延ばしたもの @test(rows_become_the_normal_form)
    #[must_use]
    pub fn bounds(&self) -> Option<Area> {
        self.points.bounds().map(|area| Area { bottom: self.low.map(|low| low.max(area.bottom)).absent(Absent::Omitted, area.bottom), ..area })
    }

    /// ずらした領域。
    ///
    /// # 契約
    /// - 後: 点も囲む矩形も (dx, dy) だけ動く @test(rows_become_the_normal_form)
    #[must_use]
    pub fn offset(&self, dx: i64, dy: i64) -> Held {
        Held { points: self.points.offset(dx, dy), low: self.low.map(|low| low.saturating_add(dy)) }
    }
}

/// CombineRgn のモード。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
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
    #[must_use]
    pub const fn of(mode: u32) -> Option<Self> {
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

/// 和。二つの並んだ区間列を一度だけ前へ読む (線形マージ)。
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
    normalized(runs)
}

/// 重なり。二つのカーソルを、終わりの早い側から前へ進める。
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
fn diff_runs(a: &[(i64, i64)], b: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    let mut j = 0usize;
    for &(al, ar) in a {
        let mut left = al;
        while j < b.len() && b.get(j).map(|run| run.1).absent(Absent::PastEnd, 0) <= left {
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
    /// 空でない矩形を上の辺の順に持つ器。
    fn new(rects: &'a [Area]) -> BandCursor<'a> {
        let mut rects: Vec<&Area> = rects.iter().filter(|rect| rect.right > rect.left && rect.bottom > rect.top).collect();
        rects.sort_by_key(|rect| (rect.top, rect.bottom, rect.left, rect.right));
        BandCursor { rects, next: 0, active: Vec::new() }
    }

    /// 行 `y` から始まる帯の x の区間の組。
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
        normalized(runs)
    }
}

/// 走査線の分解で正規の形に組み合わせる。
///
/// 全ての矩形の上下の辺の位置で帯に分け、帯ごとにモードの演算をし、同じ区間の並びが続く帯は縦に
/// 繋げる。矩形は上から下へ、同じ上なら左から右へ (guest/gdirgn.golden の GetRegionData の並び)。
#[must_use]
pub fn combine_scanline(a: &[Area], b: &[Area], mode: Mode) -> Region {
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
    Region::of_sorted(bands.finish(ys.last().copied().absent(Absent::Empty, 0)))
}

/// y の昇順で渡す。区間列が同じ間は一つの帯にまとめる。
#[derive(Default)]
struct Bands {
    top: i64,
    runs: Vec<(i64, i64)>,
    areas: Vec<Area>,
}

impl Bands {
    /// 区間の列が変わる行で直前の帯を閉じ、新しい帯を始める。
    #[flux_rs::spec(fn(&mut Self, i64, Vec<(i64, i64)>))]
    fn push(&mut self, y: i64, runs: Vec<(i64, i64)>) {
        if self.runs != runs {
            self.close(y);
            self.runs = runs;
        }
    }

    /// 直前の帯を矩形にして出力に加える。
    #[flux_rs::spec(fn(&mut Self, i64))]
    fn close(&mut self, bottom: i64) {
        for (left, right) in self.runs.drain(..) {
            self.areas.push(Area { left, top: self.top, right, bottom });
        }
        self.top = bottom;
    }

    /// 最後の帯まで閉じた順の矩形の列を返す。
    fn finish(mut self, bottom: i64) -> Vec<Area> {
        self.close(bottom);
        self.areas
    }
}

#[cfg(test)]
mod tests;

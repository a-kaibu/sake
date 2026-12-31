//! 領域: 走査線の分解で正規に持つ矩形の組と、その演算。
//!
//! 全ての矩形の上下の辺の位置で帯に分け、帯の中では x の区間を重なりも接しも無いように並べ、同じ区間の続く帯は縦に繋げる。

use sake_num::{Absent, OrAbsent as _};
use sake_geom::bands::{self, Keep};
use sake_save::Save;
use super::Rows;
use crate::geom::{Point, Rect};
use areas::Areas;

mod areas;

/// 装置の座標の矩形 (右と下は含まない)。
pub type Area = Rect<i64>;

/// 互いに重ならない空でない矩形の組 (更新の領域と描く範囲)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
#[save(valid = Region::apart)]
pub struct Region(Areas);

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
        Region(if area.is_empty() { Areas::None } else { Areas::One(area) })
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
    pub fn is_empty(&self) -> bool {
        self.0.as_slice().is_empty()
    }

    /// `area` を足す (既にある部分は足さない)。
    ///
    /// # 契約
    /// - 後: 前の点と `area` の点の和を、互いに重ならない矩形で持つ @test(regions_hold_exactly_their_points)
    pub fn add(&mut self, area: Area) {
        let mut pieces = Region::rect(area).0;
        for existing in self.0.iter() {
            pieces = pieces.iter().flat_map(|piece| piece.subtract(*existing)).collect();
        }
        self.0 = self.0.iter().chain(pieces.iter()).copied().collect();
    }

    /// `area` を除く。
    ///
    /// # 契約
    /// - 後: 前の点のうち `area` に含まれない点を、互いに重ならない矩形で持つ @test(regions_hold_exactly_their_points) @kani(gdi_region_remove)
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
        // Flux は `flat_map` と `filter` を重ねた形を扱えないので、順に足す。
        let mut common = Areas::None;
        for area in other.0.iter() {
            for part in self.0.iter() {
                let both = part.intersect(*area);
                if !both.is_empty() {
                    common.push(both);
                }
            }
        }
        Region(common)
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
    pub fn contains(&self, at: Point<i64>) -> bool {
        self.0.iter().any(|area| area.contains(at))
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
        let mut areas = Vec::new();
        for (y, spans) in rows {
            for &(left, right) in spans {
                areas.push(Area { left, top: *y, right, bottom: y.saturating_add(1) });
            }
        }
        Region(bands::combine(&areas, &[], Keep::Either).into_iter().collect())
    }

    /// ずらした領域。
    ///
    /// # 契約
    /// - 後: 全ての矩形を `by` だけずらした領域 @test(regions_hold_exactly_their_points)
    /// - 失敗: 何も変えない @test(regions_hold_exactly_their_points)
    #[must_use]
    pub fn offset(&self, by: Point<i64>) -> Region {
        Region(self.0.iter().map(|area| area.shift(by)).collect())
    }
}

/// 領域のオブジェクトと DC の clip が持つ領域。GDI の囲む矩形は、最後の矩形より下まで届くことがある (kikizake の GDI.RGN.LOOSE)。
/// 演算の結果 (`From<Region>`) では届かない。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Held {
    points: Region,
    /// 囲む矩形の下端が届く行。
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
    /// - 後: 点も囲む矩形も `by` だけ動く @test(rows_become_the_normal_form)
    #[must_use]
    pub fn offset(&self, by: Point<i64>) -> Held {
        Held { points: self.points.offset(by), low: self.low.map(|low| low.saturating_add(by.y)) }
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

/// 走査線の分解で正規の形に組み合わせる ([`sake_geom::bands`])。
///
/// 矩形は上から下へ、同じ上なら左から右へ (guest/gdirgn.golden の GetRegionData の並び)。
#[must_use]
pub fn combine_scanline(a: &[Area], b: &[Area], mode: Mode) -> Region {
    let combined = match mode {
        Mode::And => bands::combine(a, b, Keep::Both),
        Mode::Or => bands::combine(a, b, Keep::Either),
        Mode::Xor => bands::combine(a, b, Keep::One),
        Mode::Diff => bands::combine(a, b, Keep::First),
        Mode::Copy => bands::combine(a, &[], Keep::Either),
    };
    Region(combined.into_iter().collect())
}

#[cfg(test)]
mod tests;

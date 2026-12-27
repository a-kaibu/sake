//! 点線を引く輪郭を、点線の位置を測れる線の並びにする計算 (guest/d2dstroke.golden の dash.* の行)。
//!
//! 位置は変換する前の長さで測る。曲線は分けた線の長さを、変換の逆で測る。

use sake_num::{Absent, OrAbsent as _};
use super::matrix::Matrix;
use super::pen::Way;
use crate::real::Double;

mod walker;
pub use walker::{Edge, advanced, edges};

/// 点と間の一回りの、最も短い長さ (単精度の 0.1)。
pub const SHORTEST: Double = Double::from_bits(0x3FB9_9999_A000_0000);

/// 点線を引く輪郭の種類。長方形は短い辺も飛ばさない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Course {
    /// 道。
    Path,
    /// 角の丸い長方形か楕円。
    Round,
    /// 長方形。
    Rectangle,
    /// 幅か高さの一方が無い長方形。
    Line,
    /// 幅も高さも無い長方形。
    Point,
}

/// 曲線を分けた線の、曲線の中での役。
#[derive(Clone, Copy, Debug)]
pub struct Bend {
    /// 始めの点の曲線の向き。
    pub entry: Way,
    /// 終わりの点の曲線の向き。
    pub exit: Way,
    /// 曲線の始めの線か。
    pub first: bool,
    /// 曲線の終わりの線か。
    pub last: bool,
}

/// 点と間の一回りの長さと、始めの位置。
#[derive(Clone, Copy, Debug)]
pub struct Cycle {
    /// 始めの位置。
    pub phase: Double,
    /// 一回りの長さ。
    pub period: Double,
    /// 短過ぎる一回りを [`SHORTEST`] まで伸ばす倍率。
    pub scale: Double,
}

impl Edge {
    /// 位置 `at` の、始めの点からの長さ。
    ///
    /// # 契約
    /// - 後: 始めの点より前なら 0 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    fn distance(&self, at: Double) -> Double {
        if at.at_most(self.from) { Double::ZERO } else { (((at - self.from) - self.slip) * self.stride).larger(Double::ZERO) }
    }

    /// 始めの点から長さ `distance` の点。
    ///
    /// # 契約
    /// - 後: 向きの上の点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    #[must_use]
    pub fn point_after(&self, distance: Double) -> Way {
        self.start + self.direction.times(distance)
    }

    /// 位置 `at` の点。`cut` は、もう測った長さ。
    ///
    /// # 契約
    /// - 後: 終わりの位置からは終わりの点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    #[must_use]
    pub fn point(&self, at: Double, cut: Option<Double>) -> Way {
        if self.to.at_most(at) { self.finish } else { self.point_after(cut.absent_with(Absent::Omitted, || self.distance(at))) }
    }

    /// 曲線の役 `curve` の線の、始めの点から長さ `distance` の点の向き。
    ///
    /// # 契約
    /// - 後: 両端の向きを長さで分けた向き @test(sake::guests d2dstroke::the_default_host_matches_windows)
    #[must_use]
    pub fn heading_after(&self, curve: Bend, distance: Double) -> Way {
        let share = distance / ((self.ahead + self.length) - self.ahead);
        curve.exit.times(share) + curve.entry.times(Double::ONE - share)
    }

    /// 位置 `at` の点の向き。`cut` は、もう測った長さ。
    ///
    /// # 契約
    /// - 後: 直線は線の向き、曲線は [`Edge::heading_after`] の向き @test(sake::guests d2dstroke::the_default_host_matches_windows)
    #[must_use]
    pub fn heading(&self, at: Double, cut: Option<Double>) -> Way {
        match self.curve {
            None => self.direction,
            Some(curve) if self.to.at_most(at) => curve.exit,
            Some(curve) => self.heading_after(curve, cut.absent_with(Absent::Omitted, || self.distance(at))),
        }
    }

    /// 始めの点の向き。
    #[must_use]
    pub fn entry(&self) -> Way {
        self.curve.map(|curve| curve.entry).absent(Absent::Omitted, self.tangent)
    }

    /// 終わりの点の向き。
    #[must_use]
    pub fn exit(&self) -> Way {
        self.curve.map(|curve| curve.exit).absent(Absent::Omitted, self.tangent)
    }

    /// 直線か、曲線の終わりの線か。
    #[must_use]
    pub fn turns(&self) -> bool {
        self.curve.is_none_or(|curve| curve.last)
    }

    /// 長さのある線か。
    #[must_use]
    pub const fn advances(&self) -> bool {
        Double::ZERO.below(self.length)
    }
}

/// 行列 `matrix` で移した長方形の、`side` 番目の辺に直角の向き。
///
/// # 契約
/// - 後: 逆の行列の行の倍数 @test(sake::guests d2dstroke::the_default_host_matches_windows)
pub fn normal([xx, xy, yx, yy, _, _]: Matrix, side: usize) -> Way {
    let [a, b, c, d] = [xx, xy, yx, yy].map(Double::of);
    match side & 3 {
        0 => Way { x: d, y: -c },
        1 => Way { x: -b, y: a },
        2 => Way { x: -d, y: c },
        _ => Way { x: b, y: -a },
    }
}

#[cfg(test)]
mod tests;

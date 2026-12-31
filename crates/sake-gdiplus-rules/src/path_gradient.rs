//! 道のグラデーションの筆を作る計算。guest/gdippgrad.golden の全ての行とビットまで一致する。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_save::Save;
use crate::blend::Blend;
use crate::matrix::Matrix;
use crate::Point;
use sake_vector::real::Real;

/// 道のグラデーションの筆。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct PathGradient {
    /// 点を囲む長方形 (x, y, 幅, 高さ)。
    pub rect: [Real; 4],
    /// 点の並びから作ったときの点。道から作った筆では空。
    pub outline: Vec<Point>,
    /// 中心の点。
    pub center: Point,
    /// 中心の色 (ARGB)。
    pub color: u32,
    /// 点ごとの色 (ARGB)。
    pub surround: Vec<u32>,
    /// 筆から塗る面への変換。
    pub matrix: Matrix,
    /// GdipSetPathGradientGammaCorrection が渡した BOOL のまま。
    pub gamma: u32,
    /// 長方形の外の塗り方 (`GpWrapMode`)。
    pub wrap: u32,
    /// 中心の色のまま塗る形の、囲む形に対する横と縦の倍率。
    pub focus: [Real; 2],
    /// 混ぜ方。
    pub blend: Blend,
}

/// 塗り方の番号の最大 (WrapModeClamp)。
pub const CLAMP: u32 = 4;
/// 囲む色の始めの値 (不透明な白)。
const SURROUND: u32 = 0xffff_ffff;

/// 点を囲む長方形 (x, y, 幅, 高さ)。
///
/// Windows は横の最も小さい値だけ、比べる順が他と逆で、等しい値と NaN のどちらが残るかが違う。
///
/// # 契約
/// - 後: 横の最も小さい値は、等しいか NaN なら後の点の値。縦の最も小さい値と、どちらの最も大きい値も、等しいか NaN なら前の値 @test(the_path_gradient_shapes_match_the_windows_grid)
fn bounds(first: Point, others: &[Point]) -> [Real; 4] {
    let (mut least, mut most) = (first, first);
    for point in others {
        least = Point { x: least.x.smaller(point.x), y: point.y.smaller(least.y) };
        most = Point { x: point.x.larger(most.x), y: point.y.larger(most.y) };
    }
    [least.x, least.y, most.x - least.x, most.y - least.y]
}

/// 点の平均。
///
/// # 契約
/// - 拒む: 点の数が INT に入らなければ `None`
/// - 後: 前から順に足した和を、数で割った点 @test(the_path_gradient_shapes_match_the_windows_grid)
fn middle(points: &[Point]) -> Option<Point> {
    let count = Real::from_int(i32::try_from(points.len()).ok()?);
    let mut sum = Point { x: Real::ZERO, y: Real::ZERO };
    for point in points {
        sum = Point { x: sum.x + point.x, y: sum.y + point.y };
    }
    Some(Point { x: sum.x / count, y: sum.y / count })
}

/// 新しい筆の、点から決まらない所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fresh {
    /// 中心の色。
    pub color: u32,
    /// 塗り方の番号。
    pub wrap: u32,
}

impl PathGradient {
    /// 点 `points` が囲む筆。
    ///
    /// # 契約
    /// - 拒む: 塗り方が 0 から 4 でないか、点が二つより少ないか、囲む長方形の幅か高さが 0 なら `None`
    /// - 後: 中心は点の平均、囲む色は全て不透明な白、係数は一つ (1)、倍率は 0 @test(the_path_gradient_shapes_match_the_windows_grid)
    #[must_use]
    pub fn around(points: &[Point], Fresh { color, wrap }: Fresh) -> Option<PathGradient> {
        let (first, others) = points.split_first()?;
        let rect = bounds(*first, others);
        if wrap > CLAMP || others.is_empty() || rect[2].equals(Real::ZERO) || rect[3].equals(Real::ZERO) {
            return None;
        }
        Some(PathGradient {
            rect,
            outline: Vec::new(),
            center: middle(points)?,
            color,
            surround: vec![SURROUND; points.len()],
            matrix: Matrix::IDENTITY,
            gamma: 0,
            wrap,
            focus: [Real::ZERO; 2],
            blend: Blend::One(Real::ONE),
        })
    }

    /// 点の並びから作った筆として、点を持つ。
    ///
    /// # 契約
    /// - 後: 点が `points` になる @proptest(sake_gdiplus_rules::paint::radial::tests::the_center_takes_its_color_and_outside_stays_clear)
    #[must_use]
    pub fn outlined(self, points: Vec<Point>) -> PathGradient {
        PathGradient { outline: points, ..self }
    }

    /// 塗り方の番号を替える (GdipSetPathGradientWrapMode)。
    ///
    /// # 契約
    /// - 後: 4 までの番号に替わる。5 からの番号では何も変わらない @kani(gdiplus_path_gradient_wraps)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub const fn rewrap(&mut self, wrap: u32) {
        if wrap <= CLAMP {
            self.wrap = wrap;
        }
    }

    /// 囲む色を `given` に替える。
    ///
    /// # 契約
    /// - 後: `given` より後の点は、`given` の終わりの色になる。空なら変わらない @kani(gdiplus_path_gradient_colors)
    #[flux_rs::spec(fn(&mut Self, &[u32]))]
    pub fn surround_with(&mut self, given: &[u32]) {
        let Some(last) = given.last() else { return };
        self.surround.fill(*last);
        for (color, new) in self.surround.iter_mut().zip(given) {
            *color = *new;
        }
    }

    /// 囲む色を読む関数が答える数。
    ///
    /// # 契約
    /// - 後: 終わりに続く同じ色を一つに数えた数。全て同じなら 1 @kani(gdiplus_path_gradient_colors)
    #[must_use]
    pub fn told_colors(&self) -> u32 {
        let mut told = 1;
        for (at, (before, color)) in (2_u32..).zip(self.surround.iter().zip(self.surround.iter().skip(1))) {
            if before != color {
                told = at;
            }
        }
        told
    }
}

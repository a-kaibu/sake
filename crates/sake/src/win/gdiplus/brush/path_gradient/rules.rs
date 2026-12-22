//! 道のグラデーションの筆を作る計算。guest/gdippgrad.golden の全ての行とビットまで一致する。

use crate::win::gdiplus::brush::blend::Blend;
use crate::win::gdiplus::matrix::Matrix;
use crate::win::gdiplus::objects::Point;
use crate::win::gdiplus::real::Real;

/// 道のグラデーションの筆。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win) struct PathGradient {
    /// 点を囲む長方形 (x, y, 幅, 高さ)。
    pub(super) rect: [Real; 4],
    /// 中心の点。
    pub(super) center: Point,
    /// 中心の色 (ARGB)。
    pub(super) color: u32,
    /// 点ごとの色 (ARGB)。
    pub(super) surround: Vec<u32>,
    /// 筆から塗る面への変換。
    pub(super) matrix: Matrix,
    /// GdipSetPathGradientGammaCorrection が渡した BOOL のまま。
    pub(super) gamma: u32,
    /// 長方形の外の塗り方 (`GpWrapMode`)。
    pub(super) wrap: u32,
    /// 中心の色のまま塗る形の、囲む形に対する横と縦の倍率。
    pub(super) focus: [Real; 2],
    /// 混ぜ方。
    pub(super) blend: Blend,
}

/// 塗り方の番号の最大 (WrapModeClamp)。
pub(super) const CLAMP: u32 = 4;
/// 囲む色の始めの値 (不透明な白)。
const SURROUND: u32 = 0xffff_ffff;

/// 点を囲む長方形 (x, y, 幅, 高さ)。
///
/// Windows は横の最も小さい値だけ、比べる順が他と逆で、等しい値と NaN のどちらが残るかが違う。
///
/// # 契約
/// - 後: 横の最も小さい値は、等しいか NaN なら後の点の値。縦の最も小さい値と、どちらの最も大きい値も、等しいか NaN なら前の値 @test(the_path_gradient_shapes_match_the_windows_grid)
///
/// 篩型で絞らない: 点はゲストの値でどの値でも
#[flux_rs::spec(fn(Point, &[Point]) -> [Real; 4])]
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
///
/// 篩型で絞らない: 点はゲストの値でどの値でも
#[flux_rs::spec(fn(&[Point]) -> Option<Point>)]
fn middle(points: &[Point]) -> Option<Point> {
    let count = Real::from_int(i32::try_from(points.len()).ok()?);
    let mut sum = Point { x: Real::ZERO, y: Real::ZERO };
    for point in points {
        sum = Point { x: sum.x + point.x, y: sum.y + point.y };
    }
    Some(Point { x: sum.x / count, y: sum.y / count })
}

impl PathGradient {
    /// 点 `points` が囲む筆。
    ///
    /// # 契約
    /// - 拒む: 塗り方が 0 から 4 でないか、点が二つより少ないか、囲む長方形の幅か高さが 0 なら `None`
    /// - 後: 中心は点の平均、囲む色は全て不透明な白、係数は一つ (1)、倍率は 0 @test(the_path_gradient_shapes_match_the_windows_grid)
    ///
    /// 篩型で絞らない: 色と番号はゲストの値でどの値でも
    #[flux_rs::spec(fn(&[Point], (u32, u32)) -> Option<PathGradient>)]
    pub(super) fn around(points: &[Point], (color, wrap): (u32, u32)) -> Option<PathGradient> {
        let (first, others) = points.split_first()?;
        let rect = bounds(*first, others);
        if wrap > CLAMP || others.is_empty() || rect[2].equals(Real::ZERO) || rect[3].equals(Real::ZERO) {
            return None;
        }
        Some(PathGradient {
            rect,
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

    /// 塗り方の番号を替える (GdipSetPathGradientWrapMode)。
    ///
    /// # 契約
    /// - 後: 4 までの番号に替わる。5 からの番号では何も変わらない @kani(gdiplus_path_gradient_wraps)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はゲストの値でどの値でも
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub(super) const fn rewrap(&mut self, wrap: u32) {
        if wrap <= CLAMP {
            self.wrap = wrap;
        }
    }

    /// 囲む色を `given` に替える。
    ///
    /// # 契約
    /// - 後: `given` より後の点は、`given` の終わりの色になる。空なら変わらない @kani(gdiplus_path_gradient_colors)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 色はゲストの値でどの値でも
    #[flux_rs::spec(fn(&mut Self, &[u32]))]
    pub(super) fn surround_with(&mut self, given: &[u32]) {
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
    ///
    /// 篩型で絞らない: 色はゲストの値でどの値でも
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(super) fn told_colors(&self) -> u32 {
        let mut told = 1;
        for (at, (before, color)) in (2_u32..).zip(self.surround.iter().zip(self.surround.iter().skip(1))) {
            if before != color {
                told = at;
            }
        }
        told
    }
}

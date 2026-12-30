//! `GdipDrawImagePoints` の平行四辺形の描く先 (左上・右上・左下の 3 点。guest/gdipnp.golden)。

#[cfg(test)]
mod tests;

use crate::Point;
use crate::matrix::Matrix;
use sake_vector::real::Real;

/// 3 点の描く先の形。
#[derive(Clone, Copy, Debug)]
pub enum Corners {
    /// 軸に沿う長方形。始まりと大きさ `[x, y, 幅, 高さ]`。大きさが負なら裏返る。
    Upright([Real; 4]),
    /// 傾いた平行四辺形。
    Slant(Slant),
}

/// 傾いた平行四辺形の描く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Slant {
    start: Point,
    along: Point,
    down: Point,
}

impl Corners {
    /// 左上と右上と左下の点 `[start, along, down]`。
    ///
    /// # 契約
    /// - 後: 右上が左上の高さで左下が左上の真下なら `Upright`、他は `Slant` @proptest(sake_gdiplus_rules::paint::slant::tests::a_rectangle_is_upright)
    #[must_use]
    pub fn of([start, along, down]: [Point; 3]) -> Corners {
        if along.y.equals(start.y) && down.x.equals(start.x) {
            return Corners::Upright([start.x, start.y, along.x - start.x, down.y - start.y]);
        }
        Corners::Slant(Slant { start, along, down })
    }
}

impl Slant {
    /// 大きさ `[幅, 高さ]` の長方形を、この平行四辺形へ写す行列。
    ///
    /// # 契約
    /// - 後: (0, 0)、(幅, 0)、(0, 高さ) は 3 点へ写る @proptest(sake_gdiplus_rules::paint::slant::tests::the_corners_of_the_extent_land_on_the_points)
    #[must_use]
    pub fn onto(self, [wide, tall]: [Real; 2]) -> Matrix {
        let Slant { start, along, down } = self;
        Matrix::of([(along.x - start.x) / wide, (along.y - start.y) / wide, (down.x - start.x) / tall, (down.y - start.y) / tall, start.x, start.y])
    }
}

//! 描くときに使う変換。

use sake_vector::real::Real;

use super::{Graphics, Settings};
use crate::matrix::{Matrix, Order};

impl Settings {
    /// 描くのに使う変換 (移動は長さの単位)。
    #[must_use]
    pub fn placing(&self) -> Matrix {
        self.world.under(&self.base, self.page.dots())
    }

    /// 画素の中心を半画素ずらして描くか。
    ///
    /// # 契約
    /// - 後: `PixelOffsetMode` が 2 か 4 なら true @test(sake_gdiplus_rules::graphics::tests::a_shifted_drawing_is_half_a_dot_back)
    #[must_use]
    pub const fn shifted(&self) -> bool {
        matches!(self.offset, 2 | 4)
    }
}

impl Graphics {
    /// 描くのに使う変換 (移動は長さの単位)。
    #[must_use]
    pub fn placing(&self) -> Matrix {
        self.world.under(&self.base, self.page.dots())
    }

    /// 画素の中心を半画素ずらして描くか。
    ///
    /// # 契約
    /// - 後: `PixelOffsetMode` が 2 か 4 なら true @test(sake_gdiplus_rules::graphics::tests::a_shifted_drawing_is_half_a_dot_back)
    #[must_use]
    pub const fn shifted(&self) -> bool {
        matches!(self.offset, 2 | 4)
    }

    /// 図形を描くのに使う変換。
    ///
    /// # 契約
    /// - 後: ずらすなら装置の画素で左上へ半画素ずらした [`Graphics::placing`]、他はそのまま @test(sake_gdiplus_rules::graphics::tests::a_shifted_drawing_is_half_a_dot_back)
    #[must_use]
    pub fn drawing(&self) -> Matrix {
        let placing = self.placing();
        if self.shifted() {
            let back = Real::from_bits(0xbf00_0000) / self.page.dots();
            placing.translated(back, back, Order::Append)
        } else {
            placing
        }
    }
}

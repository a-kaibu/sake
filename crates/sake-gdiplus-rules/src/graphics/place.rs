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

/// `GpCoordinateSpace` の座標の空間。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    /// ワールド座標 (0)。
    World,
    /// ページ座標 (1)。
    Page,
    /// 装置の画素 (2)。
    Device,
}

impl Space {
    /// 番号の空間。他の番号は `None`。
    #[must_use]
    pub const fn of(number: u32) -> Option<Space> {
        match number {
            0 => Some(Space::World),
            1 => Some(Space::Page),
            2 => Some(Space::Device),
            _ => None,
        }
    }
}

impl Graphics {
    /// 空間 `from` の点を空間 `to` へ移す行列。ワールドがかかわれば、ワールドから相手の空間への行列かその逆。逆が無ければ `None`。
    ///
    /// # 契約
    /// - 後: 同じ空間なら恒等。画素の中心のずれは装置の画素との間のワールドの変換にだけ入る (guest/gdiptp.golden) @proptest(sake_gdiplus_rules::graphics::tests::points_moved_between_spaces)
    #[must_use]
    pub fn space_transform(&self, from: Space, to: Space) -> Option<Matrix> {
        let dots = self.page.dots();
        let device = |matrix: Matrix| matrix.scaled(dots, dots, Order::Append);
        match (from, to) {
            (Space::World, Space::World) | (Space::Page, Space::Page) | (Space::Device, Space::Device) => Some(Matrix::IDENTITY),
            (Space::World, Space::Page) => Some(self.placing()),
            (Space::World, Space::Device) => Some(device(self.drawing())),
            (Space::Page, Space::World) => self.placing().inverted(),
            (Space::Device, Space::World) => device(self.drawing()).inverted(),
            (Space::Page, Space::Device) => Some(device(Matrix::IDENTITY)),
            (Space::Device, Space::Page) => {
                let back = Real::from_int(1) / dots;
                Some(Matrix::IDENTITY.scaled(back, back, Order::Append))
            }
        }
    }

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

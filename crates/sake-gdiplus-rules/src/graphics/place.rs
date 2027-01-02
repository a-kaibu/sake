//! 描くときに使う変換。

use sake_vector::real::{Lowered, Real, Single};

use super::{Graphics, Settings};
use crate::arithmetic::Arithmetic;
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
    /// - 後: 同じ空間なら恒等。ワールドとページの間は、入れ物の外の変換を含まないワールド変換 (guest/gdipgrd.golden)。画素の中心のずれは装置の画素との間のワールドの変換にだけ入る (guest/gdiptp.golden) @proptest(sake_gdiplus_rules::graphics::tests::points_moved_between_spaces)
    #[must_use]
    pub fn space_transform(&self, from: Space, to: Space, arithmetic: Arithmetic) -> Option<Matrix> {
        match arithmetic {
            Arithmetic::Nearest => self.between::<Real>((from, to), arithmetic),
            Arithmetic::Lowered => self.between::<Lowered>((from, to), arithmetic),
        }
    }

    /// 数 `N` で計算する [`Graphics::space_transform`]。
    fn between<N: Single>(&self, spaces: (Space, Space), arithmetic: Arithmetic) -> Option<Matrix> {
        let dots = self.page.dots_in(arithmetic);
        let identity = Matrix::IDENTITY.computed_in::<N>();
        let base = self.base.computed_in::<N>();
        // 装置の画素への変換。入れ物の中では、ワールド変換を長さの単位の画素にしてから外の変換を掛ける。
        let device = |matrix: Matrix<N>| {
            let scaled = matrix.scaled(dots, dots, Order::Append);
            if base.is_identity() { scaled } else { scaled.multiplied(&base, Order::Append) }
        };
        let drawn = || {
            let world = self.world.computed_in::<N>();
            if self.shifted() {
                let half = Real::from_bits(0xbf00_0000);
                if base.is_identity() {
                    let back = arithmetic.quotient(half, dots);
                    device(world.translated(back, back, Order::Append))
                } else {
                    device(world).translated(half, half, Order::Append)
                }
            } else {
                device(world)
            }
        };
        let found = match spaces {
            (Space::World, Space::World) | (Space::Page, Space::Page) | (Space::Device, Space::Device) => Some(identity),
            (Space::World, Space::Page) => Some(self.world.computed_in()),
            (Space::World, Space::Device) => Some(drawn()),
            (Space::Page, Space::World) => self.world.computed_in::<N>().inverted(),
            (Space::Device, Space::World) => drawn().inverted(),
            (Space::Page, Space::Device) => Some(identity.scaled(dots, dots, Order::Append)),
            (Space::Device, Space::Page) => {
                let back = arithmetic.quotient(Real::ONE, dots);
                Some(identity.scaled(back, back, Order::Append))
            }
        };
        found.map(|matrix| matrix.computed_in())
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

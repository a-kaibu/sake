//! 行列の合成と、移動・拡大・傾き・回転・逆。

use sake_vector::real::Single;

use super::*;

impl<SingleNumber: Single> Matrix<SingleNumber> {
    /// 入れ物の外の変換 `base` (移動は画素) の中で、長さ 1 が `dots` 画素の単位のワールド変換 `self` が効く行列
    /// (移動はその単位)。外が恒等ならそのまま。
    ///
    /// # 契約
    /// - 後: `self` の後に、移動を `dots` で割った `base` を掛けた行列 @proptest(sake_gdiplus_rules::matrix::tests::opening_twice_composes_in_pixels)
    #[must_use]
    pub fn under(&self, base: &Matrix<SingleNumber>, dots: Real) -> Matrix<SingleNumber> {
        if base.is_identity() {
            return *self;
        }
        let dots = SingleNumber::of(dots);
        self.then(&Matrix { dx: base.dx / dots, dy: base.dy / dots, ..*base })
    }

    /// 外の変換 `base` の中でワールド変換が `self` の時に開く入れ物の、外の変換 (移動は画素)。入れ物の中の単位は
    /// 画素なので、外の長さの単位は移動にだけ掛かる (guest/gdiprandom.golden)。
    ///
    /// # 契約
    /// - 後: 移動を `dots` 倍した `self` の後に `base` を掛けた行列 @proptest(sake_gdiplus_rules::matrix::tests::opening_twice_composes_in_pixels)
    #[must_use]
    pub fn contained(&self, base: &Matrix<SingleNumber>, dots: Real) -> Matrix<SingleNumber> {
        let dots = SingleNumber::of(dots);
        Matrix { dx: self.dx * dots, dy: self.dy * dots, ..*self }.then(base)
    }

    /// 長方形 `src` (一単位が `src_dots` 画素) を長方形 `dst` へ移す行列。`src` の幅か高さが 0 なら恒等、
    /// `dst` の幅か高さが 0 なら潰れるので `None`。長方形は (x, y, 幅, 高さ)。
    ///
    /// # 契約
    /// - 後: `src` の画素の角が `dst` の角に移る @proptest(sake_gdiplus_rules::matrix::tests::a_mapping_sends_corners_to_corners)
    #[must_use]
    pub fn mapping(dst: [Real; 4], [x, y, width, height]: [Real; 4], src_dots: Real) -> Option<Matrix<SingleNumber>> {
        if width.equals(Real::ZERO) || height.equals(Real::ZERO) {
            return Some(Matrix::IDENTITY.computed_in());
        }
        let [dx, dy, across, down] = dst;
        if across.equals(Real::ZERO) || down.equals(Real::ZERO) {
            return None;
        }
        let [dx, dy, across, down, x, y, width, height, dots] = [dx, dy, across, down, x, y, width, height, src_dots].map(SingleNumber::of);
        let (sx, sy) = (across / (width * dots), down / (height * dots));
        let zero = SingleNumber::of(Real::ZERO);
        Some(Matrix { m11: sx, m12: zero, m21: zero, m22: sy, dx: dx - sx * (x * dots), dy: dy - sy * (y * dots) })
    }

    /// 長方形版の入れ物の、外の変換 (移動は画素)。`self` は長方形の対応 ([`Matrix::mapping`])、`world` と `dots` は
    /// 開いた時のワールド変換と長さの単位で、対応の後に順に掛かる。
    ///
    /// # 契約
    /// - 後: `self`、`world`、`dots` 倍、`base` の順に効く行列 @test(sake::guests gdiprectc::the_default_host_matches_windows)
    #[must_use]
    pub fn mapped(&self, world: &Matrix<SingleNumber>, base: &Matrix<SingleNumber>, dots: Real) -> Matrix<SingleNumber> {
        let placed = self.then(world);
        let dots = SingleNumber::of(dots);
        Matrix { m11: placed.m11 * dots, m12: placed.m12 * dots, m21: placed.m21 * dots, m22: placed.m22 * dots, dx: placed.dx * dots, dy: placed.dy * dots }.then(base)
    }

}

impl Matrix {
    /// `degrees` 度の回転を掛けた行列 (GdipRotateMatrix)。
    ///
    /// # 契約
    /// - 後: 前なら四つの係数、後なら全ての要素に効く @test(the_rules_match_the_windows_grid)
    #[must_use]
    pub fn rotated(&self, degrees: Real, order: Order) -> Matrix {
        let (sin, cos) = degrees.sin_cos_degrees();
        match order {
            Order::Prepend => Matrix {
                m11: dot(cos, self.m11, sin, self.m21),
                m12: dot(sin, self.m22, cos, self.m12),
                m21: cross(cos, self.m21, sin, self.m11),
                m22: cross(cos, self.m22, sin, self.m12),
                ..*self
            },
            Order::Append => Matrix {
                m11: cross(self.m11, cos, self.m12, sin),
                m12: dot(self.m11, sin, self.m12, cos),
                m21: cross(self.m21, cos, self.m22, sin),
                m22: dot(self.m21, sin, self.m22, cos),
                dx: cross(self.dx, cos, self.dy, sin),
                dy: dot(self.dx, sin, self.dy, cos),
            },
        }
    }
}

impl<SingleNumber: Single> Matrix<SingleNumber> {
    /// `by` を掛けた行列 (GdipMultiplyMatrix)。
    ///
    /// # 契約
    /// - 後: 前なら `by`、`self` の順、後なら `self`、`by` の順に効く行列 @test(the_rules_match_the_windows_grid)
    #[must_use]
    pub fn multiplied(&self, by: &Matrix<SingleNumber>, order: Order) -> Matrix<SingleNumber> {
        match order {
            Order::Prepend => by.then(self),
            Order::Append => self.then(by),
        }
    }

    /// (`x`, `y`) の移動を掛けた行列 (GdipTranslateMatrix)。
    ///
    /// # 契約
    /// - 後: 移動だけが変わる @test(the_rules_match_the_windows_grid)
    #[must_use]
    pub fn translated(&self, x: Real, y: Real, order: Order) -> Matrix<SingleNumber> {
        let (x, y) = (SingleNumber::of(x), SingleNumber::of(y));
        let (dx, dy) = match order {
            Order::Prepend => (dot(x, self.m11, y, self.m21) + self.dx, dot(x, self.m12, y, self.m22) + self.dy),
            Order::Append => (self.dx + x, self.dy + y),
        };
        Matrix { dx, dy, ..*self }
    }

    /// (`x`, `y`) 倍を掛けた行列 (GdipScaleMatrix)。
    ///
    /// # 契約
    /// - 後: 前なら四つの係数、後なら全ての要素に倍率が掛かる @test(the_rules_match_the_windows_grid)
    #[must_use]
    pub fn scaled(&self, x: Real, y: Real, order: Order) -> Matrix<SingleNumber> {
        let (x, y) = (SingleNumber::of(x), SingleNumber::of(y));
        match order {
            Order::Prepend => Matrix { m11: self.m11 * x, m12: self.m12 * x, m21: self.m21 * y, m22: self.m22 * y, ..*self },
            Order::Append => Matrix { m11: self.m11 * x, m12: self.m12 * y, m21: self.m21 * x, m22: self.m22 * y, dx: self.dx * x, dy: self.dy * y },
        }
    }

    /// 横に `x`、縦に `y` のせん断を掛けた行列 (GdipShearMatrix)。
    ///
    /// # 契約
    /// - 後: 前なら四つの係数、後なら全ての要素に効く @test(the_rules_match_the_windows_grid)
    #[must_use]
    pub fn sheared(&self, x: Real, y: Real, order: Order) -> Matrix<SingleNumber> {
        let (x, y) = (SingleNumber::of(x), SingleNumber::of(y));
        match order {
            Order::Prepend => Matrix {
                m11: self.m11 + y * self.m21,
                m12: self.m12 + y * self.m22,
                m21: self.m21 + x * self.m11,
                m22: self.m22 + x * self.m12,
                ..*self
            },
            Order::Append => Matrix {
                m11: self.m11 + x * self.m12,
                m12: self.m12 + y * self.m11,
                m21: self.m21 + x * self.m22,
                m22: self.m22 + y * self.m21,
                dx: self.dx + x * self.dy,
                dy: self.dy + y * self.dx,
            },
        }
    }

    /// 逆の行列 (GdipInvertMatrix)。
    ///
    /// # 契約
    /// - 拒む: 行列式が 0 か、逆の要素に有限でないものがあれば `None`
    /// - 後: 恒等とされる行列はそのまま、他は余因子に行列式の逆数を掛けた行列 @test(the_rules_match_the_windows_grid)
    #[must_use]
    pub fn inverted(&self) -> Option<Matrix<SingleNumber>> {
        if self.is_identity() {
            return Some(*self);
        }
        let determinant = cross(self.m11, self.m22, self.m12, self.m21);
        if determinant.real().equals(Real::ZERO) {
            return None;
        }
        let ratio = SingleNumber::of(Real::ONE) / determinant;
        let inverse = Matrix {
            m11: self.m22 * ratio,
            m12: -self.m12 * ratio,
            m21: -self.m21 * ratio,
            m22: self.m11 * ratio,
            dx: cross(self.m21, self.dy, self.m22, self.dx) * ratio,
            dy: cross(self.m12, self.dx, self.m11, self.dy) * ratio,
        };
        inverse.computed_in::<Real>().elements().iter().all(|element| element.is_finite()).then_some(inverse)
    }

    /// 長方形 (x, y, 幅, 高さ) の左上・右上・左下を `places` の三点へ移す行列 (GdipCreateMatrix3)。
    ///
    /// # 契約
    /// - 拒む: 行列式の大きさが [`FLAT`] より小さければ (潰れた長方形) `None`
    /// - 後: 三点を通る変換。位置が大きさよりずっと大きい長方形では、行列式の丸めの誤差がそのまま残る。掛ける順は NaN の内容を決める @test(the_rules_match_the_windows_grid) @test(the_line_shapes_match_the_windows_grid)
    #[must_use]
    pub fn onto(rect: [Real; 4], places: [Point; 3]) -> Option<Matrix<SingleNumber>> {
        let [x, y, width, height] = rect.map(SingleNumber::of);
        let [origin, right, below] = places.map(|place| (SingleNumber::of(place.x), SingleNumber::of(place.y)));
        let corner = cross(x + width, y + height, x, y);
        let determinant = corner + cross(-height, x, y, width);
        if determinant.real().abs().below(FLAT) {
            return None;
        }
        let ratio = SingleNumber::of(Real::ONE) / determinant;
        let along = |size: SingleNumber, to: SingleNumber, from: SingleNumber| dot(size, to, -size, from) * ratio;
        let shift = |from: SingleNumber, at_right: SingleNumber, at_below: SingleNumber| (dot(-x * height, at_right, corner, from) + -y * width * at_below) * ratio;
        Some(Matrix {
            m11: along(height, right.0, origin.0),
            m12: along(height, right.1, origin.1),
            m21: along(width, below.0, origin.0),
            m22: along(width, below.1, origin.1),
            dx: shift(origin.0, right.0, below.0),
            dy: shift(origin.1, right.1, below.1),
        })
    }
}

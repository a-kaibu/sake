//! 三角形の値の平面と、画素の中心での値。どれも単精度で、計算の順も規則の内。
//!
//! 節: D3D9.SHADE.GOURAUD と D3D8.SHADE.PLANE (位置 0 の値に、縦、横の順で変化を足す。面積の逆数を
//! 先に作る)、D3D9.DRAW.RHW (遠近の値は同次の座標の逆数を掛けて補間し、画素で割る)、D3D9.STAGE.PROJFOOT (足跡は 2 × 2 画素の左上からの差)、
//! D3D9.SHADE.FLAT。

mod quad;
mod varied;

pub(super) use self::varied::{Even, Run};

use sake_num::{Absent, OrAbsent as _};

use super::aniso::Footprint;
use super::color::Rgba;
use super::stage::Varied;
use super::vertex::Values;
use crate::single::narrow;

/// 一つの値の平面。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Plane {
    /// 位置 0 の値。
    constant: f32,
    /// 右と下へ 1 画素の変化。
    slope: [f32; 2],
}

/// 三角形の頂点の、画素の中心を 0.5 とする位置。
#[derive(Clone, Copy, Debug)]
pub(super) struct Places([[f32; 2]; 3]);

impl Places {
    /// 画素の中心を整数とする位置 `places` の三角形。
    ///
    /// # 契約
    /// - 後: 0.5 を足した位置 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn new(places: [[f32; 2]; 3]) -> Self {
        Places(places.map(|place| place.map(|at| at + 0.5)))
    }

    /// 頂点の間の差と、面積の二倍。
    ///
    /// # 契約
    /// - 後: 一つ目から二つ目、一つ目から三つ目への差と、その外積 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn edges(&self) -> ([f32; 2], [f32; 2], f32) {
        let Places([[x0, y0], [x1, y1], [x2, y2]]) = *self;
        let (one, two) = ([x1 - x0, y1 - y0], [x2 - x0, y2 - y0]);
        (one, two, (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0))
    }

    /// 位置 0 の値に変化を足す平面。
    ///
    /// # 契約
    /// - 後: 変化に面積の逆数を掛けた平面 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn plane(&self, [a, b, c]: [f32; 3]) -> Plane {
        let ([x1, y1], [x2, y2], area) = self.edges();
        let scale = 1.0 / area;
        let (one, two) = (b - a, c - a);
        let slope = [(one * y2 - two * y1) * scale, (two * x1 - one * x2) * scale];
        let (Places([[x0, y0], _, _]), [across, down]) = (*self, slope);
        Plane { constant: (a - across * x0) - down * y0, slope }
    }
}

impl Plane {
    /// 位置 `at` の値。
    ///
    /// # 契約
    /// - 後: 縦、横の順に足した値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn at(&self, [x, y]: [f32; 2]) -> f32 {
        let [across, down] = self.slope;
        self.constant + down * y + across * x
    }
}

/// 遠近の値の戻し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Near {
    /// 割らない (同次の座標の逆数がどれも 1)。
    Even,
    /// 補間した同次の座標の逆数で割る (変換した頂点)。
    Divided,
    /// 補間した同次の座標の逆数の、逆数を掛ける (変換する頂点)。
    Scaled,
}

/// 三角形の値の元。
#[derive(Clone, Debug)]
pub(super) struct Slopes {
    /// 値の平面。
    pub(super) planes: Values<Plane>,
    /// 遠近の値の戻し方。
    pub(super) near: Near,
    /// 平らな塗りの、初めの頂点の色。反射の色はいつも補間する。
    pub(super) flat: Option<Rgba>,
}

/// 三角形の一つの画素。
#[derive(Clone, Copy, Debug)]
pub(super) struct Spot<'a> {
    /// 値の元。
    surface: &'a Slopes,
    /// 足跡を取る 2 × 2 画素の、左上の画素の中心。
    first: [f32; 2],
    /// 画素の中心。
    center: [f32; 2],
    /// 同次の座標の逆数 ([`Near::Scaled`] ならその逆数)。
    weight: f32,
}

/// 描く先の番号 `base` から数えた画素 `at` を含む、描く先の偶数番目からの 2 画素の、初めの画素の中心。
///
/// # 契約
/// - 後: 描く先の番号が偶数なら画素そのもの、奇数なら一つ前の中心 (D3D8.TEX.QUAD) @kani(fixed3d_pairs)
pub(super) fn paired(at: u16, base: u16) -> f32 {
    f32::from(at) + 0.5 - f32::from((at ^ base) & 1)
}

impl Slopes {
    /// 描く先の `base` から数えた画素 `pixel` の値。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn spot(&self, pixel: [u16; 2], base: [u16; 2]) -> Spot<'_> {
        let center = pixel.map(|at| f32::from(at) + 0.5);
        let ([column, row], [left, top]) = (pixel, base);
        Spot { surface: self, first: [paired(column, left), paired(row, top)], center, weight: self.near.weight(&self.planes.rhw(), center) }
    }
}

impl Slopes {
    /// 段 `stage` の座標の、位置 `at` の値。
    ///
    /// # 契約
    /// - 後: 補間した値に、補間した同次の座標の逆数の逆数を掛けた値 (色と違い、割らない)。割る値のある座標は、同じに戻した割る値で割る @test(sake::guests d3d8mip::the_default_host_matches_windows) @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn coordinates(&self, stage: usize, at: [f32; 2]) -> [f64; 2] {
        let rhw = self.planes.rhw();
        let scale = if self.near == Near::Even { 1.0 } else { 1.0 / rhw.at(at) };
        let [u, v, q] = self.planes.coordinates_of(stage);
        let [u, v] = [u, v].map(|plane| f64::from(plane.at(at) * scale));
        // 割る値が 1 の座標は、割る値の平面が同次の座標の逆数の平面と同じ。
        if q == rhw && self.near != Near::Even {
            return [u, v];
        }
        let q = f64::from(q.at(at) * scale);
        [u / q, v / q]
    }
}

impl Slopes {
    /// 段 `stage` の座標の三つ目の成分の、位置 `at` の値。割る値では割らない。
    ///
    /// # 契約
    /// - 後: 横と縦と同じに遠近を戻した値 @test(sake::guests d3d8psdep::the_default_host_matches_windows)
    fn third(&self, stage: usize, at: [f32; 2]) -> f32 {
        let scale = if self.near == Near::Even { 1.0 } else { 1.0 / self.planes.rhw().at(at) };
        self.planes.third_of(stage).at(at) * scale
    }

    /// 段 `stage` の座標を割る値の、位置 `at` の値。
    ///
    /// # 契約
    /// - 後: 遠近を戻した値。割らない座標は 1 @test(sake::guests d3d8solidproj::the_default_host_matches_windows)
    fn divisor(&self, stage: usize, at: [f32; 2]) -> f32 {
        let rhw = self.planes.rhw();
        let [_, _, q] = self.planes.coordinates_of(stage);
        // 割る値が 1 の座標は、割る値の平面が同次の座標の逆数の平面と同じ。
        if self.near == Near::Even {
            q.at(at)
        } else if q == rhw {
            1.0
        } else {
            q.at(at) * (1.0 / rhw.at(at))
        }
    }

    /// 段 `stage` の座標の四つ目の成分の、位置 `at` の値。
    ///
    /// # 契約
    /// - 後: 横と縦と同じに遠近を戻した値 @test(sake::guests d3d8ps14::the_default_host_matches_windows)
    fn fourth(&self, stage: usize, at: [f32; 2]) -> f32 {
        let scale = if self.near == Near::Even { 1.0 } else { 1.0 / self.planes.rhw().at(at) };
        self.planes.fourth_of(stage).at(at) * scale
    }
}

impl Near {
    /// 頂点の値 `values` の、補間する一揃い。
    ///
    /// # 契約
    /// - 後: 遠近の値に同次の座標の逆数を掛けた一揃い。割らないならそのまま @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn weighed(self, values: Values) -> Values {
        match self {
            Near::Even => values,
            Near::Divided | Near::Scaled => values.weighed(values.rhw()),
        }
    }

    /// 同次の座標の逆数の平面 `rhw` の、位置 `at` での重み。
    ///
    /// # 契約
    /// - 後: 割るなら補間した値、掛けるならその逆数、他は 1 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn weight(self, rhw: &Plane, at: [f32; 2]) -> f32 {
        match self {
            Near::Even => 1.0,
            Near::Divided => rhw.at(at),
            Near::Scaled => 1.0 / rhw.at(at),
        }
    }

    /// 補間した値 `value` を重み `weight` で戻した値。
    ///
    /// # 契約
    /// - 後: 割るか掛けた値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn restored(self, value: f32, weight: f32) -> f32 {
        match self {
            Near::Even => value,
            Near::Divided => value / weight,
            Near::Scaled => value * weight,
        }
    }

    /// 補間した一揃い `values` の、遠近の値を戻した一揃い。
    ///
    /// # 契約
    /// - 後: 割るか、逆数を掛けた値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn whole(self, values: Values) -> Values {
        match self {
            Near::Even => values,
            Near::Divided => values.divided(values.rhw()),
            Near::Scaled => values.weighed(1.0 / values.rhw()),
        }
    }
}

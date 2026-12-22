//! 三角形の値の平面と、画素の中心での値。どれも単精度で、計算の順も規則の内。
//!
//! 節: D3D9.SHADE.GOURAUD (変換した頂点: 初めの頂点の値に、縦、横の順で変化を足す)、D3D9.DRAW.XYZ (変換する頂点: 位置 0 の値に足し、面積の逆数を
//! 先に作る)、D3D9.DRAW.RHW (遠近の値は同次の座標の逆数を掛けて補間し、画素で割る)、D3D9.STAGE.PROJFOOT (足跡は 2 × 2 画素の左上からの差)、
//! D3D9.SHADE.FLAT。

use super::aniso::Footprint;
use super::color::Rgba;
use super::stage::Varied;
use super::vertex::Values;
use crate::win::single::narrow;

/// 一つの値の平面。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Plane {
    /// 位置 `origin` の値。
    constant: f32,
    /// 右と下へ 1 画素の変化。
    slope: [f32; 2],
    /// 値の元の位置。
    origin: [f32; 2],
}

/// 三角形の頂点の、画素の中心を 0.5 とする位置。
#[derive(Clone, Copy, Debug)]
pub(super) struct Places([[f32; 2]; 3]);

impl Places {
    /// 画素の中心を整数とする位置 `places` の三角形。
    ///
    /// # 契約
    /// - 後: 0.5 を足した位置 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn([[f32; _]; _]) -> Self)]
    pub(super) fn new(places: [[f32; 2]; 3]) -> Self {
        Places(places.map(|place| place.map(|at| at + 0.5)))
    }

    /// 頂点の間の差と、面積の二倍。
    ///
    /// # 契約
    /// - 後: 一つ目から二つ目、一つ目から三つ目への差と、その外積 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> ([f32; _], [f32; _], f32))]
    fn edges(&self) -> ([f32; 2], [f32; 2], f32) {
        let Places([[x0, y0], [x1, y1], [x2, y2]]) = *self;
        let (one, two) = ([x1 - x0, y1 - y0], [x2 - x0, y2 - y0]);
        (one, two, (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0))
    }

    /// 初めの頂点の値に変化を足す平面。
    ///
    /// # 契約
    /// - 後: 変化を面積で割った平面 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, [f32; _]) -> Plane)]
    pub(super) fn cornered(&self, [a, b, c]: [f32; 3]) -> Plane {
        let ([x1, y1], [x2, y2], area) = self.edges();
        let (one, two) = (b - a, c - a);
        let Places([origin, _, _]) = *self;
        Plane { constant: a, slope: if crate::k(5) { let s = 1.0 / area; [(one * y2 - two * y1) * s, (two * x1 - one * x2) * s] } else { [(one * y2 - two * y1) / area, (two * x1 - one * x2) / area] }, origin }
    }

    /// 位置 0 の値に変化を足す平面。
    ///
    /// # 契約
    /// - 後: 変化に面積の逆数を掛けた平面 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, [f32; _]) -> Plane)]
    pub(super) fn zeroed(&self, [a, b, c]: [f32; 3]) -> Plane {
        let ([x1, y1], [x2, y2], area) = self.edges();
        let scale = 1.0 / area;
        let (one, two) = (b - a, c - a);
        let slope = [(one * y2 - two * y1) * scale, (two * x1 - one * x2) * scale];
        let (Places([[x0, y0], _, _]), [across, down]) = (*self, slope);
        Plane { constant: (a - across * x0) - down * y0, slope, origin: [0.0; 2] }
    }
}

impl Plane {
    /// 位置 `at` の値。
    ///
    /// # 契約
    /// - 後: 縦、横の順に足した値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, [f32; _]) -> f32)]
    fn at(&self, [x, y]: [f32; 2]) -> f32 {
        let ([across, down], [left, top]) = (self.slope, self.origin);
        if crate::k(2) { self.constant + across * (x - left) + down * (y - top) } else if crate::k(3) { down.mul_add(y - top, across.mul_add(x - left, self.constant)) } else if crate::k(4) { across.mul_add(x - left, down.mul_add(y - top, self.constant)) } else { self.constant + down * (y - top) + across * (x - left) }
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
    /// 足跡を求める、位置 0 からの平面。
    pub(super) quad: Values<Plane>,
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
    /// 画素の番号。
    pixel: [u16; 2],
    /// 画素の中心。
    center: [f32; 2],
    /// 同次の座標の逆数 ([`Near::Scaled`] ならその逆数)。
    weight: f32,
}

impl Slopes {
    /// 画素 `pixel` の値。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 画素はどれでも (平面は全ての位置で定まる)
    #[flux_rs::spec(fn(&Self, [u16; _]) -> Spot)]
    pub(super) fn spot(&self, pixel: [u16; 2]) -> Spot<'_> {
        let center = pixel.map(|at| f32::from(at) + 0.5);
        Spot { surface: self, pixel, center, weight: self.near.weight(&self.planes.rhw(), center) }
    }
}

impl Near {
    /// 同次の座標の逆数の平面 `rhw` の、位置 `at` での重み。
    ///
    /// # 契約
    /// - 後: 割るなら補間した値、掛けるならその逆数、他は 1 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(Self, &Plane, [f32; _]) -> f32)]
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
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, f32, f32) -> f32)]
    fn restored(self, value: f32, weight: f32) -> f32 {
        let value = value * (if crate::k(20) { 1.0000005 } else if crate::k(21) { 0.9999995 } else if crate::k(22) { 1.00001 } else if crate::k(23) { 0.99999 } else { 1.0 });
        match self {
            Near::Even => value,
            Near::Divided => if crate::k(1) { value * (1.0 / weight) } else { value / weight },
            Near::Scaled => value * weight,
        }
    }
}

/// 横・縦を割る値で割った、倍精度の座標。
///
/// # 契約
/// - 後: 二つの商 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn([f32; _]) -> [f64; _])]
fn divided([u, v, q]: [f32; 3]) -> [f64; 2] {
    let q = f64::from(q);
    [f64::from(u) / q, f64::from(v) / q]
}

impl Spot<'_> {
    /// 平面 `plane` の、画素の中心の値。
    ///
    /// # 契約
    /// - 後: 遠近を戻した値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Plane) -> f32)]
    fn value(&self, plane: &Plane) -> f32 {
        self.surface.near.restored(plane.at(self.center), self.weight)
    }
}

impl Varied for Spot<'_> {
    #[flux_rs::spec(fn(&Self) -> f32)]
    fn depth(&self) -> f32 {
        self.surface.planes.depth().at(self.center)
    }

    #[flux_rs::spec(fn(&Self) -> f32)]
    fn distance(&self) -> f32 {
        1.0 / self.surface.planes.rhw().at(self.center)
    }

    #[flux_rs::spec(fn(&Self) -> [f32; _])]
    fn diffuse(&self) -> Rgba {
        self.surface.flat.map_or_else(|| self.surface.planes.diffuse().map(|plane| self.value(&plane)), |diffuse| diffuse)
    }

    #[flux_rs::spec(fn(&Self) -> [f32; _])]
    fn specular(&self) -> Rgba {
        self.surface.planes.specular().map(|plane| self.value(&plane))
    }

    #[flux_rs::spec(fn(&Self, usize) -> [f64; _])]
    fn coordinates(&self, stage: usize) -> [f64; 2] {
        divided(self.surface.planes.coordinates_of(stage).map(|plane| self.value(&plane)))
    }

    /// 篩型で絞らない: 段の番号はどの値でも (無ければ既定の値)
    #[flux_rs::spec(fn(&Self, usize) -> Footprint)]
    fn footprint(&self, stage: usize) -> Footprint {
        let Slopes { quad, near, .. } = self.surface;
        let [left, top] = self.pixel.map(|at| f32::from(at & !1) + 0.5);
        let set = quad.coordinates_of(stage);
        let at = |place: [f32; 2]| {
            let weight = near.weight(&quad.rhw(), place);
            divided(set.map(|plane| near.restored(plane.at(place), weight)))
        };
        let ([u, v], [ru, rv], [du, dv]) = (at([left, top]), at([left + 1.0, top]), at([left, top + 1.0]));
        Footprint { across: [narrow(ru - u), narrow(rv - v)], down: [narrow(du - u), narrow(dv - v)] }
    }
}

/// 点と線の画素の値。
#[derive(Clone, Copy, Debug)]
pub(super) struct Even(pub(super) Values);

impl Varied for Even {
    #[flux_rs::spec(fn(&Self) -> f32)]
    fn depth(&self) -> f32 {
        self.0.depth()
    }

    #[flux_rs::spec(fn(&Self) -> f32)]
    fn distance(&self) -> f32 {
        1.0 / self.0.rhw()
    }

    #[flux_rs::spec(fn(&Self) -> [f32; _])]
    fn diffuse(&self) -> Rgba {
        self.0.diffuse()
    }

    #[flux_rs::spec(fn(&Self) -> [f32; _])]
    fn specular(&self) -> Rgba {
        self.0.specular()
    }

    #[flux_rs::spec(fn(&Self, usize) -> [f64; _])]
    fn coordinates(&self, stage: usize) -> [f64; 2] {
        divided(self.0.coordinates_of(stage))
    }

    /// 篩型で絞らない: 段の番号はどの値でも (無ければ既定の値)
    #[flux_rs::spec(fn(&Self, usize) -> Footprint)]
    fn footprint(&self, _stage: usize) -> Footprint {
        Footprint::default()
    }
}

/// 点と線の画素の値。
#[derive(Clone, Copy, Debug)]
pub(super) struct Along { pub(super) values: Values, pub(super) quad: [Values; 2], pub(super) tall: bool }

impl Varied for Along {
    #[flux_rs::spec(fn(&Self) -> f32)]
    fn depth(&self) -> f32 {
        self.values.depth()
    }

    #[flux_rs::spec(fn(&Self) -> f32)]
    fn distance(&self) -> f32 {
        1.0 / self.values.rhw()
    }

    #[flux_rs::spec(fn(&Self) -> [f32; _])]
    fn diffuse(&self) -> Rgba {
        self.values.diffuse()
    }

    #[flux_rs::spec(fn(&Self) -> [f32; _])]
    fn specular(&self) -> Rgba {
        self.values.specular()
    }

    #[flux_rs::spec(fn(&Self, usize) -> [f64; _])]
    fn coordinates(&self, stage: usize) -> [f64; 2] {
        divided(self.values.coordinates_of(stage))
    }

    /// 篩型で絞らない: 段の番号はどの値でも (無ければ既定の値)
    #[flux_rs::spec(fn(&Self, usize) -> Footprint)]
    fn footprint(&self, stage: usize) -> Footprint {
        let [one, two] = self.quad.map(|v| divided(v.coordinates_of(stage)));
        let ([u, v], [ru, rv]) = (one, two);
        let along = [narrow(ru - u), narrow(rv - v)];
        if self.tall { Footprint { across: [0.0; 2], down: along } } else { Footprint { across: along, down: [0.0; 2] } }
    }
}

//! 平面の上の画素の、段が読む値。

use super::*;

/// 横・縦を割る値で割った、倍精度の座標。
///
/// # 契約
/// - 後: 二つの商 @test(sake::guests d3d8scene::the_default_host_matches_windows)
pub(super) fn divided([u, v, q]: [f32; 3]) -> [f64; 2] {
    let q = f64::from(q);
    [f64::from(u) / q, f64::from(v) / q]
}

impl Spot<'_> {
    /// 平面 `plane` の、画素の中心の値。
    ///
    /// # 契約
    /// - 後: 遠近を戻した値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn value(&self, plane: &Plane) -> f32 {
        self.surface.near.restored(plane.at(self.center), self.weight)
    }
}

impl Varied for Spot<'_> {
    fn depth(&self) -> f32 {
        self.surface.planes.depth().at(self.center)
    }

    fn distance(&self) -> f32 {
        1.0 / self.surface.planes.rhw().at(self.center)
    }

    fn diffuse(&self) -> Rgba {
        self.surface.flat.absent_with(Absent::Omitted, || self.surface.planes.diffuse().map(|plane| self.value(&plane)))
    }

    fn specular(&self) -> Rgba {
        self.surface.planes.specular().map(|plane| self.value(&plane))
    }

    fn fog(&self) -> f32 {
        self.value(&self.surface.planes.fog())
    }

    fn coordinates(&self, stage: usize) -> [f64; 2] {
        self.surface.coordinates(stage, self.center)
    }

    fn third(&self, stage: usize) -> f32 {
        self.surface.third(stage, self.center)
    }

    fn divisor(&self, stage: usize) -> f32 {
        self.surface.divisor(stage, self.center)
    }

    fn fourth(&self, stage: usize) -> f32 {
        self.surface.fourth(stage, self.center)
    }

    fn around(&self, stage: usize) -> [[f32; 3]; 3] {
        let [left, top] = self.first;
        [[left, top], [left + 1.0, top], [left, top + 1.0]].map(|place| {
            let [u, v] = self.surface.coordinates(stage, place).map(narrow);
            [u, v, self.surface.third(stage, place) / self.surface.divisor(stage, place)]
        })
    }

    fn footprint(&self, stage: usize) -> Footprint {
        let [left, top] = self.first;
        let at = |place: [f32; 2]| self.surface.coordinates(stage, place);
        let ([u, v], [ru, rv], [du, dv]) = (at([left, top]), at([left + 1.0, top]), at([left, top + 1.0]));
        Footprint { across: [narrow(ru - u), narrow(rv - v)], down: [narrow(du - u), narrow(dv - v)] }
    }
}

/// 点の画素の値。
#[derive(Clone, Copy, Debug)]
pub(in crate::fixed3d) struct Even(pub(in crate::fixed3d) Values);

impl Varied for Even {
    fn depth(&self) -> f32 {
        self.0.depth()
    }

    fn distance(&self) -> f32 {
        1.0 / self.0.rhw()
    }

    fn diffuse(&self) -> Rgba {
        self.0.diffuse()
    }

    fn specular(&self) -> Rgba {
        self.0.specular()
    }

    fn fog(&self) -> f32 {
        self.0.fog()
    }

    fn coordinates(&self, stage: usize) -> [f64; 2] {
        divided(self.0.coordinates_of(stage))
    }

    fn third(&self, stage: usize) -> f32 {
        self.0.third_of(stage)
    }

    fn divisor(&self, stage: usize) -> f32 {
        let [_, _, q] = self.0.coordinates_of(stage);
        q
    }

    fn fourth(&self, stage: usize) -> f32 {
        self.0.fourth_of(stage)
    }

    fn footprint(&self, _stage: usize) -> Footprint {
        Footprint::default()
    }

    fn around(&self, stage: usize) -> [[f32; 3]; 3] {
        let [u, v] = self.coordinates(stage).map(narrow);
        [[u, v, self.depthwise(stage)]; 3]
    }
}

/// 線の画素の値。
#[derive(Clone, Copy, Debug)]
pub(in crate::fixed3d) struct Run {
    /// 画素の中心の値。
    pub(in crate::fixed3d) values: Values,
    /// 長い向きの、画素を含む偶数番目からの 2 画素の値。
    pub(in crate::fixed3d) pair: [Values; 2],
    /// 縦に長いか。
    pub(in crate::fixed3d) tall: bool,
}

impl Varied for Run {
    fn depth(&self) -> f32 {
        self.values.depth()
    }

    fn distance(&self) -> f32 {
        1.0 / self.values.rhw()
    }

    fn diffuse(&self) -> Rgba {
        self.values.diffuse()
    }

    fn specular(&self) -> Rgba {
        self.values.specular()
    }

    fn fog(&self) -> f32 {
        self.values.fog()
    }

    fn coordinates(&self, stage: usize) -> [f64; 2] {
        divided(self.values.coordinates_of(stage))
    }

    fn third(&self, stage: usize) -> f32 {
        self.values.third_of(stage)
    }

    fn divisor(&self, stage: usize) -> f32 {
        let [_, _, q] = self.values.coordinates_of(stage);
        q
    }

    fn fourth(&self, stage: usize) -> f32 {
        self.values.fourth_of(stage)
    }

    fn around(&self, stage: usize) -> [[f32; 3]; 3] {
        let [here, next] = self.pair.map(|values| {
            let [_, _, q] = values.coordinates_of(stage);
            let [u, v] = divided(values.coordinates_of(stage)).map(narrow);
            [u, v, values.third_of(stage) / q]
        });
        if self.tall { [here, here, next] } else { [here, next, here] }
    }

    fn footprint(&self, stage: usize) -> Footprint {
        let [[u, v], [next_u, next_v]] = self.pair.map(|values| divided(values.coordinates_of(stage)));
        let along = [narrow(next_u - u), narrow(next_v - v)];
        if self.tall { Footprint { across: [0.0; 2], down: along } } else { Footprint { across: along, down: [0.0; 2] } }
    }
}

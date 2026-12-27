//! 視点と、光の当たり方をまとめて頂点の色を作る。

use super::*;

/// 一つの光が頂点へ届く量。
#[derive(Clone, Copy)]
pub(super) struct Arrival {
    /// 光から頂点への向き。
    pub(super) ray: Vector,
    /// 弱まった強さ。
    pub(super) strength: f32,
    pub(super) distance: f32,
}

/// スポットの円錐。中心の向きは [`Light::along`]。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cone {
    pub(super) inner: f32,
    pub(super) outer: f32,
    pub(super) falloff: f32,
}

impl Cone {
    /// 中心の向きとの角の cos が `facing` の向きへ出る割合。
    pub(super) fn share(&self, facing: f32) -> Option<f32> {
        if facing >= self.inner {
            Some(1.0)
        } else if facing <= self.outer {
            None
        } else {
            Some(libm::powf((facing - self.outer) / (self.inner - self.outer), self.falloff))
        }
    }
}

/// 描画一回の間は変わらない、灯す計算の材料。
#[derive(Clone, Debug, PartialEq)]
pub struct Rig {
    /// 灯っている光。
    pub lights: Vec<Light>,
    /// 材料。
    pub material: Material,
    /// 色の源。
    pub sources: Sources,
    /// 鏡面の色を求めるか (SPECULARENABLE)。
    pub shiny: bool,
    /// 鏡面の向きを頂点ごとの目への向きで求めるか (LOCALVIEWER)。
    pub local: bool,
    /// 環境光 (D3DCOLOR)。
    pub ambient: u32,
    /// 頂点を目を原点とする空間へ写す行列。無ければ頂点の空間のまま灯す (Direct3D 5・6)。
    pub(super) camera: Option<Camera>,
}

/// 頂点を目を原点とする空間へ写す行列。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub(super) rows: [Vector; 3],
    pub(super) shift: Vector,
    /// 3x3 の逆行列の行。法線には、この転置を掛ける。
    pub(super) normal: [Vector; 3],
    /// 写した法線の長さを 1 に揃えるか (NORMALIZENORMALS)。
    pub(super) evened: bool,
}

impl Camera {
    /// world と view の積 `both` から。`evened` なら法線の長さを 1 に揃える。
    #[must_use]
    pub fn new(both: &Matrix, evened: bool) -> Self {
        let rows = rows(both);
        Self { rows, shift: shift(both), normal: inverse(&rows), evened }
    }

    pub(super) fn moved(&self, bare: &Bare) -> (Vector, Vector) {
        let normal = turned(bare.normal, &self.normal);
        (plus(through(bare.at, &self.rows), self.shift), if self.evened { unit(normal).absent(Absent::DividedByZero, normal) } else { normal })
    }
}

impl Rig {
    /// 光・材料・色の源・目の空間への行列から。`shiny`・`local`・`ambient` は欄を後で書き換える。
    #[must_use]
    pub const fn new(lights: Vec<Light>, material: Material, sources: Sources, camera: Camera) -> Self {
        Self { lights, material, sources, shiny: false, local: true, ambient: 0, camera: Some(camera) }
    }

    /// Direct3D 5・6 の装置の灯り。頂点の空間のまま灯し、強さが 0 以下の材料は鏡面を持たない。
    #[must_use]
    pub const fn early(lights: Vec<Light>, material: Material, sources: Sources) -> Self {
        Self { lights, material, sources, shiny: false, local: true, ambient: 0, camera: None }
    }

    /// 頂点の拡散の色と鏡面の色。
    #[must_use]
    pub fn shade(&self, bare: &Bare) -> [u32; 2] {
        let (at, normal) = self.camera.as_ref().map(|camera| camera.moved(bare)).absent(Absent::Omitted, (bare.at, bare.normal));
        let material = &self.material;
        let pick = |source: Source, own: [f32; 4]| match source {
            Source::Material => [own[0], own[1], own[2]],
            Source::Diffuse => channels(bare.color),
            Source::Specular => channels(bare.specular),
        };
        let surface = pick(self.sources.diffuse, material.diffuse);
        let around = pick(self.sources.ambient, material.ambient);
        let gleam = pick(self.sources.specular, material.specular);
        let glow = pick(self.sources.emissive, material.emissive);
        // 強さが 0 以下の材料は、Direct3D 7 では 1 として扱い、Direct3D 5・6 では鏡面を持たない。
        let power = self.shiny.then_some(material.power).and_then(|power| if power > 0.0 { Some(power) } else { self.camera.map(|_| 1.0) });
        let mut diffuse = [0.0f32; 3];
        let mut specular = [0.0f32; 3];
        for light in &self.lights {
            let Some(arrival) = light.arrival(at) else { continue };
            add(&mut diffuse, around, light.ambient, arrival.strength);
            let facing = dot(normal, arrival.ray.map(|part| -part));
            if facing <= 0.0 {
                continue;
            }
            if let Some(power) = power {
                add(&mut specular, gleam, light.specular, self.glint(light, at, normal, &arrival, power));
            }
            add(&mut diffuse, surface, light.diffuse, facing * arrival.strength);
        }
        // 環境光は材料の環境の色を掛けて足し、放つ色はそのまま足す (実機: d3d7light.golden の emis-half)。
        add(&mut diffuse, channels(self.ambient), around, 1.0);
        add(&mut diffuse, glow, [1.0; 3], 1.0);
        let alpha = match self.sources.diffuse {
            Source::Material => nearest(material.diffuse[3]) << 24,
            Source::Diffuse => bare.color & 0xff00_0000,
            Source::Specular => bare.specular & 0xff00_0000,
        };
        [packed(diffuse.map(nearest)) | alpha, packed(specular.map(nearest)) | bare.specular & 0xff00_0000]
    }

    /// 鏡面の明るさに、光の強さを掛けたもの。向きが法線の裏なら 0。D3DLIGHT と D3DLIGHT2 では、法線との内積は 1 で止まる。
    pub(super) fn glint(&self, light: &Light, at: Vector, normal: Vector, arrival: &Arrival, power: f32) -> f32 {
        let (toward, share) = match light.gloss {
            Gloss::Halfway(way) => (Some(way), arrival.strength / arrival.distance),
            Gloss::ByState if !self.local => (unit(minus([0.0, 0.0, -1.0], arrival.ray)), arrival.strength),
            Gloss::ByState => (unit(minus([0.0; 3], at)).and_then(|seen| unit(minus(seen, arrival.ray))), arrival.strength),
            Gloss::Viewer(eye) => (unit(minus(eye, times(at, light.scale))).and_then(|seen| unit(minus(seen, arrival.ray))), arrival.strength),
        };
        let facing = toward.map(|way| dot(normal, way)).absent(Absent::Omitted, 0.0);
        let facing = match light.law {
            Law::Seven => facing,
            Law::First | Law::Second => facing.min(1.0),
        };
        if facing > 0.0 { curved(light.law, facing, power) * share } else { 0.0 }
    }
}

/// 内積 `facing` を `power` 乗した明るさ。表の近い二つの値を補間する (実機: guest/d3d7shine.golden)。近い値は、Direct3D 7 では最も近い点、
/// ほかでは手前の点 (guest/d3d6glow.golden)。
pub(super) fn curved(law: Law, facing: f32, power: f32) -> f32 {
    let place = facing * STEPS;
    let near = match law {
        Law::Seven => place.round(),
        Law::First | Law::Second => place.floor(),
    };
    if near >= STEPS {
        return 1.0;
    }
    let value = libm::powf(near / STEPS, power);
    value + (libm::powf((near + 1.0) / STEPS, power) - value) * (place - near)
}

pub(super) fn rows(m: &Matrix) -> [Vector; 3] {
    [0, 4, 8].map(|at| three(m, at))
}

pub(super) fn shift(m: &Matrix) -> Vector {
    three(m, 12)
}

pub(super) fn three(m: &Matrix, at: usize) -> Vector {
    [at, at.saturating_add(1), at.saturating_add(2)].map(|index| m.get(index).map(|word| f32::from_bits(*word)).absent(Absent::PastEnd, 0.0))
}

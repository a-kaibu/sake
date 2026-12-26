//! 頂点の光の計算 (GL_LIGHTING。kikizake の opengl の light-*・lighting-*・interp-open-9、Windows 実機)。

use sake_num::{Absent, OrAbsent};
use crate::enable::{Cap, Enables};
use crate::light::{Glow, LIGHTS, Light, Lighting, Material, Scales};
use crate::number::narrow;
use crate::shape::corner::zip;

/// 光の入り切り。
const CAPS: [Cap; LIGHTS] = [Cap::Light0, Cap::Light1, Cap::Light2, Cap::Light3, Cap::Light4, Cap::Light5, Cap::Light6, Cap::Light7];

/// 冪の表の、終わりの番号。
const LAST: f64 = 255.0;

/// 余弦 `cosine` の、鋭さ `exponent` の冪。
///
/// # 契約
/// - 後: 冪が 0.0005 になる余弦から 1 までを 255 に分けた表の、最も近い点の値。それより小さい余弦は 0、表の終わりより大きい余弦は 1 @test(powers_come_from_a_table) @test(sake::guests gldraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも
#[must_use]
fn power(cosine: f32, exponent: f32) -> f32 {
    let exponent = f64::from(exponent);
    let lower = if exponent == 0.0 { 0.0 } else { libm::pow(0.0005, exponent.recip()) };
    let past = cosine - narrow(lower);
    if past < 0.0 || past.is_nan() {
        return 0.0;
    }
    let at = f64::from((past * narrow(LAST / (1.0 - lower)) + 0.5).trunc());
    if at > LAST { 1.0 } else { narrow(libm::pow(lower + at * ((1.0 - lower) / LAST), exponent)) }
}

/// 二つの向きの内積。
///
/// # 契約
/// - 後: 三つの積を先頭から足した和 @test(lights_add_up)
///
/// 篩型で絞らない: どの向きでも
const fn dot([a, b, c]: [f32; 3], [d, e, f]: [f32; 3]) -> f32 {
    a * d + b * e + c * f
}

/// 色の明るさ。
///
/// # 契約
/// - 後: 赤 0.3・緑 0.59・青 0.11 の割合の和 @test(indexes_move_between_the_material_indexes)
///
/// 篩型で絞らない: どの色でも
const fn luma(color: Glow) -> f32 {
    let [red, green, blue, _] = color.scaled(Scales::ONE);
    0.30 * red + 0.59 * green + 0.11 * blue
}

/// 0 でない向き `vector` の、長さ 1 の向きと長さ。
///
/// # 契約
/// - 後: 長さの逆数を成分ごとに掛けた向き。長さが 0 の向きは 0 のまま @test(lights_add_up) @test(sake::guests gldraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの向きでも
#[must_use]
pub fn unit(vector: [f32; 3]) -> ([f32; 3], f32) {
    let length = dot(vector, vector).sqrt();
    if length == 0.0 {
        return ([0.0; 3], 0.0);
    }
    let inverse = length.recip();
    (vector.map(|part| part * inverse), length)
}

/// 照らされる点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// 目の座標。
    pub eye: [f32; 4],
    /// 目の座標の法線。
    pub normal: [f32; 3],
}

/// 一つの光が点に届く強さ。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ray {
    /// 円錐と距離による弱まり。
    factor: f32,
    /// 拡散光の割合。
    diffuse: f32,
    /// 鏡面光の割合。
    specular: f32,
}

impl Light {
    /// 点の場所によらず、弱まらない光か。
    ///
    /// # 契約
    /// - 後: 向きの光で、円錐が無く、目の位置を使わなければ真 @test(cones_and_distances_weaken_the_light)
    fn is_even(&self, local: bool) -> bool {
        let [_, _, _, w] = self.position;
        w == 0.0 && !local && !self.has_cone()
    }

    /// 円錐の中だけを照らす光か。
    ///
    /// # 契約
    /// - 後: 円錐の角度が 180 でなければ真 @test(cones_and_distances_weaken_the_light)
    const fn has_cone(&self) -> bool {
        self.cutoff.to_bits() != 180f32.to_bits()
    }

    /// 距離 `length` での弱まり。
    ///
    /// # 契約
    /// - 後: `(定数 + 一次 * 距離) + (二次 * 距離) * 距離` の逆数。和が 0 なら弱まらない @test(cones_and_distances_weaken_the_light) @test(sake::guests gldraw::the_default_host_matches_windows)
    fn faded(&self, length: f32) -> f32 {
        let [constant, linear, quadratic] = self.attenuation;
        let sum = (constant + linear * length) + quadratic * length * length;
        if sum == 0.0 { 1.0 } else { sum.recip() }
    }
}

impl Spot {
    /// 光 `light` の届く強さ。鏡面光は `shininess` があるときだけ計算する。
    ///
    /// # 契約
    /// - 拒む: 点が円錐の外なら `None`
    /// - 後: 向きの余弦と、[`power`] の鏡面光と円錐の弱まり @test(lights_add_up) @test(cones_and_distances_weaken_the_light)
    fn reached(&self, light: &Light, local: bool, shininess: Option<f32>) -> Option<Ray> {
        let ([x, y, z, w], [lx, ly, lz, lw]) = (self.eye, light.position);
        let (far, near) = (lw.recip(), w.recip());
        let toward = if lw == 0.0 { [lx, ly, lz] } else { [lx * far - x * near, ly * far - y * near, lz * far - z * near] };
        let (toward, length) = unit(toward);
        let cone = if light.has_cone() {
            let (direction, _) = unit(light.direction);
            let along = -dot(toward, direction);
            if along <= 0.0 || along < narrow(libm::cos(f64::from(light.cutoff).to_radians())) {
                return None;
            }
            power(along, light.exponent)
        } else {
            1.0
        };
        let factor = if lw == 0.0 { cone } else { cone * light.faded(length) };
        let diffuse = dot(self.normal, toward);
        if diffuse <= 0.0 {
            return Some(Ray { factor, diffuse: 0.0, specular: 0.0 });
        }
        let specular = shininess.map(|shininess| {
            let ([tx, ty, tz], [vx, vy, vz]) = (toward, if local { unit([x, y, z]).0.map(|part| -part) } else { [0.0, 0.0, 1.0] });
            power(dot(self.normal, unit([tx + vx, ty + vy, tz + vz]).0), shininess)
        }).absent(Absent::Unset, 0.0);
        Some(Ray { factor, diffuse, specular })
    }
}

impl Lighting {
    /// 入っている光。
    ///
    /// # 契約
    /// - 後: 番号の順。切れている光の所は `None` @test(lights_add_up)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    fn lit(&self, enables: Enables) -> [Option<&Light>; LIGHTS] {
        let mut lit = [None; LIGHTS];
        for (slot, (light, cap)) in lit.iter_mut().zip(self.lights.iter().zip(CAPS)) {
            if enables.has(cap) {
                *slot = Some(light);
            }
        }
        lit
    }

    /// 点 `spot` の、材質 `material` の色。成分の倍率は `scales`。
    ///
    /// # 契約
    /// - 後: 放射・場面の環境光・入っている光の和を 0 から 1 に止めた色。アルファは拡散光のもの。和は倍率を掛けた値で取り、
    ///   弱まらない光だけなら環境光を先に全て足し、光ごとに鏡面光・拡散光を足す。他は光の順に、弱まる光は環境光・鏡面光・
    ///   拡散光の和に弱まりを掛けてから足す @test(lights_add_up) @test(cones_and_distances_weaken_the_light) @test(sake::guests gldraw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    pub fn shade(&self, enables: Enables, material: &Material, spot: &Spot, scales: Scales) -> [f32; 4] {
        let [red, green, blue, _] = material.specular;
        let shininess = (red != 0.0 || green != 0.0 || blue != 0.0).then(|| material.shininess.get());
        let (add, by) = (|sum: f32, part: f32| sum + part, |light: f32, material: f32| light * material);
        let mut sum = zip(material.emission.scaled(scales), zip(self.scene.scaled(scales), material.ambient, by), add);
        let lit = self.lit(enables);
        let ambient = |light: &Light| zip(light.ambient.scaled(scales), material.ambient, by);
        let even = lit.iter().flatten().all(|light| light.is_even(self.local_viewer));
        if even {
            for light in lit.iter().flatten() {
                sum = zip(sum, ambient(light), add);
            }
        }
        for light in lit.iter().flatten() {
            let Some(ray) = spot.reached(light, self.local_viewer, shininess) else { continue };
            let diffuse = zip(light.diffuse.scaled(scales), material.diffuse, by).map(|part| ray.diffuse * part);
            let specular = zip(light.specular.scaled(scales), material.specular, by).map(|part| ray.specular * part);
            sum = if light.is_even(self.local_viewer) {
                let sum = if even { sum } else { zip(sum, ambient(light), add) };
                zip(zip(sum, specular, add), diffuse, add)
            } else {
                let one = zip(zip(ambient(light), specular, add), diffuse, add);
                zip(sum, one, |sum, one| sum + one * ray.factor)
            };
        }
        let ([red, green, blue, _], [_, _, _, alpha], [_, _, _, scale]) = (sum, material.diffuse, scales.get());
        zip([red, green, blue, alpha * scale], scales.get(), |part, scale| part.clamp(0.0, scale) * scale.recip())
    }

    /// 点 `spot` の、材質 `material` の色の番号。
    ///
    /// # 契約
    /// - 後: 環境光の番号から、拡散光の強さで拡散光の番号へ、鏡面光の強さで鏡面光の番号へ動かした番号。鏡面光の番号を
    ///   超えない @test(indexes_move_between_the_material_indexes) @test(sake::guests gldraw::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn shade_index(&self, enables: Enables, material: &Material, spot: &Spot) -> f32 {
        let (mut diffused, mut shone) = (0.0, 0.0);
        for light in self.lit(enables).iter().flatten() {
            if let Some(ray) = spot.reached(light, self.local_viewer, Some(material.shininess.get())) {
                diffused += ray.factor * luma(light.diffuse) * ray.diffuse;
                shone += ray.factor * luma(light.specular) * ray.specular;
            }
        }
        let ([ambient, diffuse, specular], shone) = (material.indexes, shone.min(1.0));
        ((ambient + shone * (specular - ambient)) + (1.0 - shone) * (diffused * (diffuse - ambient))).min(specular)
    }
}

#[cfg(test)]
mod tests {
    use super::{Spot, power};
    use crate::enable::{Cap, Enables};
    use crate::format::Number;
    use crate::light::{LightScalar, Lighting, Material, Scales, Shininess};
    use crate::matrix::Matrix;

    fn start() -> (Lighting, Enables, Scales) {
        let format = Number::new(1).unwrap().format();
        let mut enables = Enables::default();
        enables.switch(Cap::Light0, true);
        (Lighting::new(format), enables, Scales::new(format))
    }

    const FACING: Spot = Spot { eye: [0.0, 0.0, 0.0, 1.0], normal: [0.0, 0.0, 1.0] };

    #[test]
    fn powers_come_from_a_table() {
        assert_eq!([power(1.0, 10.0), power(0.1, 10.0), power(0.3, 0.0), power(-0.1, 0.0), power(f32::NAN, 1.0)], [1.0, 0.0, 1.0, 0.0, 0.0]);
        assert!((power(0.75, 2.0) - 0.5625).abs() < 0.01);
    }

    #[test]
    fn lights_add_up() {
        let (lighting, enables, scales) = start();
        let near = |color: [f32; 4], expected: [f32; 4]| assert!(color.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-3), "{color:?}");
        // 環境光 0.2 * 0.2 と、正面からの拡散光 0.8。
        near(lighting.shade(enables, &Material::START, &FACING, scales), [0.84, 0.84, 0.84, 1.0]);
        near(lighting.shade(Enables::default(), &Material::START, &FACING, scales), [0.04, 0.04, 0.04, 1.0]);
        near(lighting.shade(enables, &Material::START, &Spot { normal: [0.0, 0.0, -1.0], ..FACING }, scales), [0.04, 0.04, 0.04, 1.0]);
        let shiny = Material { specular: [1.0; 4], diffuse: [0.0, 0.0, 0.0, 0.5], shininess: Shininess::new(5.0).unwrap(), ..Material::START };
        near(lighting.shade(enables, &shiny, &FACING, scales), [1.0, 1.0, 1.0, 0.5]);
        let local = Lighting { local_viewer: true, ..lighting };
        near(local.shade(enables, &shiny, &Spot { eye: [0.0, 0.0, -2.0, 1.0], ..FACING }, scales), [1.0, 1.0, 1.0, 0.5]);
    }

    #[test]
    fn cones_and_distances_weaken_the_light() {
        let (mut lighting, enables, scales) = start();
        let [light, ..] = &mut lighting.lights;
        light.place([0.0, 0.0, 2.0, 1.0], &Matrix::IDENTITY);
        light.set(LightScalar::LinearAttenuation, 0.5).unwrap();
        let red = |lighting: &Lighting, spot: &Spot| lighting.shade(enables, &Material::START, spot, scales)[0];
        assert!((red(&lighting, &FACING) - 0.44).abs() < 1e-3);
        lighting.lights[0].set(LightScalar::SpotCutoff, 10.0).unwrap();
        assert!((red(&lighting, &FACING) - 0.44).abs() < 1e-3);
        assert!((red(&lighting, &Spot { eye: [2.0, 0.0, 0.0, 1.0], ..FACING }) - 0.04).abs() < 1e-3);
    }

    #[test]
    fn indexes_move_between_the_material_indexes() {
        let (lighting, enables, _) = start();
        let material = Material { indexes: [2.0, 10.0, 20.0], shininess: Shininess::new(1.0).unwrap(), ..Material::START };
        assert_eq!(lighting.shade_index(Enables::default(), &material, &FACING), 2.0);
        assert_eq!(lighting.shade_index(enables, &material, &FACING), 20.0);
        assert_eq!(lighting.shade_index(enables, &material, &Spot { normal: [0.0, 1.0, 0.0], ..FACING }), 2.0);
    }
}

#[cfg(test)]
mod unit_tests {
    use proptest::prelude::*;

    use super::unit;

    fn part() -> impl Strategy<Value = f32> {
        prop_oneof![-100.0..100.0_f32, Just(0.0)]
    }

    proptest! {
        #[test]
        fn a_unit_vector_keeps_the_direction(vector in [part(), part(), part()]) {
            let (direction, length) = unit(vector);
            if length == 0.0 {
                prop_assert_eq!(direction, [0.0; 3]);
            } else {
                let size: f32 = direction.iter().map(|part| part * part).sum();
                prop_assert!((size - 1.0).abs() < 1e-5);
                for (made, given) in direction.iter().zip(vector) {
                    prop_assert!((made * length - given).abs() <= given.abs() * 1e-5 + 1e-5);
                }
            }
        }
    }
}

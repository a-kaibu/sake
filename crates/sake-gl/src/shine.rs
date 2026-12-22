//! 頂点の光の計算 (GL_LIGHTING。kikizake の opengl の light-*・lighting-*・interp-open-9、Windows 実機)。

use crate::enable::{Cap, Enables};
use crate::light::{LIGHTS, Light, Lighting, Material, Scales};
use crate::number::narrow;
use crate::shape::corner::zip;

/// 光の入り切り。
const CAPS: [Cap; LIGHTS] = [Cap::Light0, Cap::Light1, Cap::Light2, Cap::Light3, Cap::Light4, Cap::Light5, Cap::Light6, Cap::Light7];

/// 冪の表の、終わりの番号。
const LAST: f64 = 255.0;

/// 余弦 `cosine` の、鋭さ `exponent` の冪。
///
/// # 契約
/// - 後: 冪が 0.0005 になる余弦から 1 までを 256 に分けた表の、最も近い点の値。それより小さい余弦は 0 @test(powers_come_from_a_table)
///
/// 篩型で絞らない: どの値でも
#[must_use]
#[flux_rs::spec(fn(f32, f32) -> f32)]
fn power(cosine: f32, exponent: f32) -> f32 {
    let lower = if exponent == 0.0 { 0.0 } else { narrow(libm::pow(0.0005, f64::from(exponent.recip()))) };
    if cosine < lower || cosine.is_nan() {
        return 0.0;
    }
    let lower = f64::from(lower);
    let span = 1.0 - lower;
    let at = ((f64::from(cosine.min(1.0)) - lower) * (LAST / span)).round_ties_even();
    narrow(libm::pow(lower + at * (span / LAST), f64::from(exponent)))
}

/// 二つの向きの内積。
///
/// # 契約
/// - 後: 三つの積を先頭から足した和 @test(lights_add_up)
///
/// 篩型で絞らない: どの向きでも
#[flux_rs::spec(fn([f32; 3], [f32; 3]) -> f32)]
const fn dot([a, b, c]: [f32; 3], [d, e, f]: [f32; 3]) -> f32 {
    a * d + b * e + c * f
}

/// 色の明るさ。
///
/// # 契約
/// - 後: 赤 0.3・緑 0.59・青 0.11 の割合の和 @test(indexes_move_between_the_material_indexes)
///
/// 篩型で絞らない: どの色でも
#[flux_rs::spec(fn([f32; 4]) -> f32)]
const fn luma([red, green, blue, _]: [f32; 4]) -> f32 {
    0.30 * red + 0.59 * green + 0.11 * blue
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

impl Spot {
    /// 光 `light` の届く強さ。鏡面光は `shininess` があるときだけ計算する。
    ///
    /// # 契約
    /// - 拒む: 点が円錐の外なら `None`
    /// - 後: 向きの余弦と、[`power`] の鏡面光と円錐の弱まり @test(lights_add_up) @test(cones_and_distances_weaken_the_light)
    fn reached(&self, light: &Light, local: bool, shininess: Option<f32>) -> Option<Ray> {
        let ([x, y, z, w], [lx, ly, lz, lw]) = (self.eye, light.position);
        let scale = if w == 0.0 { 1.0 } else { w.recip() };
        let toward = if lw == 0.0 { [lx, ly, lz] } else { [lx / lw - x * scale, ly / lw - y * scale, lz / lw - z * scale] };
        let length = dot(toward, toward).sqrt();
        let diffuse = if length > 0.0 { (dot(self.normal, toward) / length).max(0.0) } else { 0.0 };
        let cone = if light.cutoff.to_bits() == 180f32.to_bits() {
            1.0
        } else {
            let norm = length * dot(light.direction, light.direction).sqrt();
            let along = if norm > 0.0 { (-dot(toward, light.direction) / norm).clamp(-1.0, 1.0) } else { 0.0 };
            if along < libm::cosf(light.cutoff.to_radians()).max(0.0) {
                return None;
            }
            power(along, light.exponent)
        };
        let [constant, linear, quadratic] = light.attenuation;
        let far = if lw == 0.0 { 1.0 } else { (constant + linear * length + quadratic * length * length).recip() };
        let specular = shininess.filter(|_| diffuse > 0.0).map_or(0.0, |shininess| {
            let sight = [x, y, z];
            let norm = dot(sight, sight).sqrt();
            let view = if local && norm > 0.0 { sight.map(|part| -part / norm) } else { [0.0, 0.0, 1.0] };
            let ([tx, ty, tz], [vx, vy, vz]) = (toward, view);
            let half = [tx / length + vx, ty / length + vy, tz / length + vz];
            let norm = dot(half, half).sqrt();
            power(if norm > 0.0 { dot(self.normal, half) / norm } else { 0.0 }, shininess)
        });
        Some(Ray { factor: cone * far, diffuse, specular })
    }
}

impl Lighting {
    /// 点 `spot` の、材質 `material` の色。成分の倍率は `scales`。
    ///
    /// # 契約
    /// - 後: 放射・場面の環境光・入っている光の和を 0 から 1 に止めた色。アルファは拡散光のもの @test(lights_add_up) @test(cones_and_distances_weaken_the_light)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, Enables, &Material, &Spot, Scales) -> [f32; 4])]
    pub fn shade(&self, enables: Enables, material: &Material, spot: &Spot, scales: Scales) -> [f32; 4] {
        let [red, green, blue, _] = material.specular;
        let shininess = (red != 0.0 || green != 0.0 || blue != 0.0).then(|| material.shininess.get());
        let mut sum = zip(material.emission, zip(self.scene, material.ambient, |scene, ambient| scene * ambient), |emission, scene| emission + scene);
        for (light, cap) in self.lights.iter().zip(CAPS) {
            let Some(ray) = enables.has(cap).then(|| spot.reached(light, self.local_viewer, shininess)).flatten() else { continue };
            let ambient = zip(light.ambient, material.ambient, |light, material| light * material);
            let diffuse = zip(light.diffuse, material.diffuse, |light, material| ray.diffuse * light * material);
            let specular = zip(light.specular, material.specular, |light, material| ray.specular * light * material);
            let one = zip(zip(ambient, diffuse, |ambient, diffuse| ambient + diffuse), specular, |sum, specular| sum + specular);
            // 弱まりは、成分の倍率を掛けた値に掛かる。
            let one = if ray.factor.to_bits() == 1f32.to_bits() { one } else { zip(one, scales.get(), |value, scale| (value * scale * ray.factor) / scale) };
            sum = zip(sum, one, |sum, one| sum + one);
        }
        let ([red, green, blue, _], [_, _, _, alpha]) = (sum, material.diffuse);
        [red, green, blue, alpha].map(|part| part.clamp(0.0, 1.0))
    }

    /// 点 `spot` の、材質 `material` の色の番号。
    ///
    /// # 契約
    /// - 後: 環境光の番号から、拡散光の強さで拡散光の番号へ、鏡面光の強さで鏡面光の番号へ動かした番号。鏡面光の番号を超えない @test(indexes_move_between_the_material_indexes)
    #[must_use]
    pub fn shade_index(&self, enables: Enables, material: &Material, spot: &Spot) -> f32 {
        let (mut diffused, mut shone) = (0.0, 0.0);
        for (light, cap) in self.lights.iter().zip(CAPS) {
            if let Some(ray) = enables.has(cap).then(|| spot.reached(light, self.local_viewer, Some(material.shininess.get()))).flatten() {
                diffused += ray.factor * (ray.diffuse * luma(light.diffuse));
                shone += ray.factor * (ray.specular * luma(light.specular));
            }
        }
        let ([ambient, diffuse, specular], shone) = (material.indexes, shone.min(1.0));
        (ambient + diffused * (1.0 - shone) * (diffuse - ambient) + shone * (specular - ambient)).min(specular)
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

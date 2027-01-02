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

proptest::proptest! {
    /// 倍率を掛けたままの色は倍率の中にあり、1/倍率を掛けると光の色になる。
    #[test]
    fn scaled_light_is_the_light_before_dividing(x in -1.0f32..1.0, y in -1.0f32..1.0, z in -1.0f32..1.0) {
        let (lighting, enables, scales) = start();
        let spot = Spot { eye: [0.0, 0.0, 0.0, 1.0], normal: [x, y, z] };
        let scaled = lighting.shade_scaled(enables, &Material::START, &spot, scales);
        let color = lighting.shade(enables, &Material::START, &spot, scales);
        for ((scaled, color), scale) in scaled.into_iter().zip(color).zip(scales.get()) {
            proptest::prop_assert!((0.0..=scale).contains(&scaled));
            proptest::prop_assert_eq!((scaled * scale.recip()).to_bits(), color.to_bits());
        }
    }
}

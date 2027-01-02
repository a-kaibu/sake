use super::{Glow, Light, LightScalar, Lighting, Material, MaterialColor, MaterialValue, Scales, Shininess, Tracked};
use crate::error::GlError;
use crate::format::{Format, Number};
use crate::matrix::Matrix;
use crate::names::Face;

fn format(number: u32) -> Format {
    Number::new(number).unwrap().format()
}

#[test]
fn emission_is_kept_in_the_channels_scale() {
    let kept = |number, value| Scales::new(format(number)).round_trip([value; 4]).map(f32::to_bits);
    // 霧の色の 0.668 は 8 ビットで 0x3f2b020d、0.941 は 5 ビットで 0x3f70e560 に読める (fog-rects-*)。アルファは 8 ビット。
    assert_eq!(kept(1, 0.668), [0x3f2b_020d; 4]);
    assert_eq!(kept(19, 0.941)[..3], [0x3f70_e560; 3]);
    assert_eq!(kept(9, 0.668), [0.668f32.to_bits(); 4]);
    let mut lighting = Lighting::new(format(1));
    lighting.set_material(Face::Front, MaterialValue::Color(Tracked::Emission, [0.668; 4]), false);
    let [front, back] = lighting.materials;
    assert_eq!((front, back), (Material { emission: Glow::new([0.668; 4]), ..Material::START }, Material::START));
    // 読む値は倍率を往復し、計算に使う値は倍率を一度だけ掛ける。
    assert_eq!(front.color(MaterialColor::Emission, Scales::new(format(1))).map(f32::to_bits), [0x3f2b_020d; 4]);
    assert_eq!(front.emission.scaled(Scales::new(format(1))), [0.668 * 255.0; 4]);
}

#[test]
fn lights_start_as_the_specification_says() {
    let lighting = Lighting::new(format(1));
    let first = lighting.lights[0];
    assert_eq!((first.ambient, first.diffuse, first.specular), (Glow::new([0.0, 0.0, 0.0, 1.0]), Glow::new([1.0; 4]), Glow::new([1.0; 4])));
    assert!(lighting.lights[1..].iter().all(|light| light.diffuse == Glow::new([0.0, 0.0, 0.0, 1.0]) && light.specular == light.diffuse));
    // 初めの場面の環境光は、赤が 8 ビットなら 0x3e4ccccf、違えば 0x3e4ccccd に読める (defaults-*)。
    let ambient = |number| Lighting::new(format(number)).scene.shown(Scales::new(format(number))).map(f32::to_bits);
    assert_eq!(ambient(1), [0x3e4c_cccf, 0x3e4c_cccf, 0x3e4c_cccf, 0x3f80_0000]);
    assert_eq!(ambient(19), [0x3e4c_cccd, 0x3e4c_cccd, 0x3e4c_cccd, 0x3f80_0000]);
    assert_eq!(ambient(25), [0x3e4c_cccd, 0x3e4c_cccd, 0x3e4c_ccce, 0x3f80_0000]);
    assert_eq!((first.position, first.direction, first.cutoff), ([0.0, 0.0, 1.0, 0.0], [0.0, 0.0, -1.0], 180.0));
    let names = [0x3fff, 0x4000, 0x4007, 0x4008].map(|word| lighting.numbered(word).map(|(index, light)| (index, light == first)));
    assert_eq!(names, [None, Some((0, true)), Some((7, false)), None]);
}

#[test]
fn light_scalars_have_ranges() {
    let ranges = [(LightScalar::SpotExponent, 128.0), (LightScalar::SpotCutoff, 90.0), (LightScalar::ConstantAttenuation, 1e30), (LightScalar::LinearAttenuation, 1e30), (LightScalar::QuadraticAttenuation, 1e30)];
    for (which, most) in ranges {
        let mut light = Light::start(true);
        light.set(which, most).unwrap();
        let kept = light;
        assert_eq!(light.set(which, -1.0), Err(GlError::InvalidValue));
        assert_eq!((light, light.get(which)), (kept, most));
        assert_eq!(LightScalar::ALL.iter().filter(|other| light.get(**other) == most).count(), 1);
    }
    let mut light = Light::start(true);
    assert_eq!([90.5, 179.0, 181.0].map(|cutoff| light.set(LightScalar::SpotCutoff, cutoff)), [Err(GlError::InvalidValue); 3]);
    assert_eq!((light.set(LightScalar::SpotCutoff, 180.0), light.set(LightScalar::SpotExponent, 128.5)), (Ok(()), Err(GlError::InvalidValue)));
}

#[test]
fn light_positions_follow_the_xy_path() {
    let mut light = Light::start(true);
    let shifted = Matrix::translation(1.0, 2.0, 3.0);
    light.place([5.0, 6.0, 7.0, 0.0], &shifted);
    assert_eq!(light.position, [5.0, 6.0, 7.0, 0.0]);
    // x と y を混ぜる行列では、向きの光 (w が 0) にも x と y の平行移動が足される。
    let Matrix([a, _, c, d]) = shifted;
    let mixed = Matrix([a, [1.0, 1.0, 0.0, 0.0], c, d]);
    light.place([5.0, 6.0, 7.0, 0.0], &mixed);
    assert_eq!(light.position, [12.0, 8.0, 7.0, 0.0]);
}

#[test]
fn spot_directions_turn_with_the_inverse() {
    let mut light = Light::start(true);
    light.aim([1.0, 2.0, 4.0], &Matrix::IDENTITY.scaled(0.5, 0.5, 0.5));
    assert_eq!(light.direction, [0.5, 1.0, 2.0]);
    // 平行移動の無い行列の下の行があると、光の位置と向きの積が効く。
    light.place([3.0, 5.0, 7.0, 2.0], &Matrix::IDENTITY);
    let Matrix([a, b, c, _]) = Matrix::IDENTITY;
    light.aim([1.0, 2.0, 4.0], &Matrix([a, b, c, [1.0, 0.0, 2.0, 1.0]]));
    assert_eq!(light.direction, [-40.0, 2.0, -78.0]);
}

/// 今の色が追う色は glMaterial で変わらず、追わない面と色は変わる。
#[test]
fn tracked_colors_ignore_material_calls() {
    let (red, blue) = ([1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0]);
    let mut lighting = Lighting::new(format(1));
    lighting.tracking = (Face::Front, Tracked::Diffuse);
    lighting.track(red);
    lighting.set_material(Face::FrontAndBack, MaterialValue::Color(Tracked::AmbientAndDiffuse, blue), true);
    assert_eq!(lighting.materials, [Material { ambient: blue, diffuse: red, ..Material::START }, Material { ambient: blue, diffuse: blue, ..Material::START }]);
    lighting.set_material(Face::FrontAndBack, MaterialValue::Color(Tracked::Diffuse, blue), false);
    assert_eq!(lighting.materials.map(|material| material.diffuse), [blue; 2]);
    lighting.set_material(Face::Back, MaterialValue::Shininess(Shininess::new(128.0).unwrap()), false);
    lighting.set_material(Face::Front, MaterialValue::Indexes([1.0, 2.0, 3.0]), false);
    assert_eq!(lighting.materials.map(|material| (material.shininess.get(), material.indexes)), [(0.0, [1.0, 2.0, 3.0]), (128.0, [0.0, 1.0, 1.0])]);
    lighting.tracking = (Face::Back, Tracked::Specular);
    lighting.track(red);
    lighting.tracking = (Face::FrontAndBack, Tracked::Emission);
    lighting.track(blue);
    assert_eq!(lighting.materials.map(|material| (material.specular, material.emission)), [([0.0, 0.0, 0.0, 1.0], Glow::new(blue)), (red, Glow::new(blue))]);
}

#[test]
fn shininess_has_a_range() {
    assert_eq!([0.0, 9.5, 128.0].map(|value| Shininess::new(value).unwrap().get()), [0.0, 9.5, 128.0]);
    assert_eq!([-0.5, 128.5, f32::NAN].map(Shininess::new), [Err(GlError::InvalidValue); 3]);
}

proptest::proptest! {
    #[test]
    fn pack_spot_directions_ignore_the_translation(direction in [-8.0f32..8.0, -8.0f32..8.0, -8.0f32..8.0], shift in -8.0f32..8.0) {
        let mut light = Light::start(true);
        light.aim_by_pack(direction, &crate::matrix::Matrix::translation(shift, shift, shift));
        proptest::prop_assert_eq!(light.direction, direction);
    }
}

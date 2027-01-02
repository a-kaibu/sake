use proptest::prelude::*;

use super::*;
use crate::fixed3d::CoordinateCodes;
use crate::fixed3d::format::Format;
use crate::fixed3d::generation::Generation;
use crate::fixed3d::texture::{Address, Body, Filter, Level, Texture};

/// D3DTA の番号。
const DIFFUSE: u32 = 0;
const CURRENT: u32 = 1;
const TEXTURE: u32 = 2;
const FACTOR: u32 = 3;
/// D3DTOP の番号。
const SELECT_FIRST: u32 = 2;
const SELECT_SECOND: u32 = 3;
const MODULATE: u32 = 4;

fn texture() -> Texture<'static> {
    let level = Level { width: 1, height: 1, pitch: 4, texels: &[0, 0, 0, 0] };
    Texture { level, smaller: Vec::new(), format: Format::of(21).unwrap(), palette: &[], address: [Address::Wrap; 2], border: 0, filter: Filter::Point, mips: None, body: Body::Flat, subtexel: Generation::Eight, key: None }
}

/// 番号の色とアルファの演算と、テクスチャの段。座標は作らず、凹凸の行列は 0。
pub(in crate::fixed3d::stage) fn stage(color: (u32, [u32; 3]), alpha: (u32, [u32; 3]), texture: Option<Texture<'_>>) -> Stage<'_> {
    let coordinates = Coordinates::of(CoordinateCodes { index: 0, flags: 0 }, [0.0; 16]).unwrap();
    Stage::new(color, alpha, texture, coordinates, ([0.0; 4], [0.0; 2])).unwrap()
}

fn step<'a>(stage: &'a Stage<'a>) -> Step<'a> {
    Step { index: 0, stage, moved: None, sampled: true, work: Work::Combine { opacity: Opacity::Combined, ahead: None } }
}

#[test]
fn a_modulate_stage_takes_the_direct_path_and_others_do_not() {
    let modulate = (MODULATE, [CURRENT, TEXTURE, CURRENT]);
    let select = (SELECT_FIRST, [CURRENT, TEXTURE, CURRENT]);
    for (color, alpha, textured, taken) in [
        (modulate, select, true, true),
        ((MODULATE, [CURRENT, TEXTURE, DIFFUSE]), select, true, true),
        (modulate, select, false, false),
        (select, select, false, false),
        ((MODULATE, [CURRENT, CURRENT, TEXTURE]), select, true, false),
        (select, select, true, true),
        (modulate, modulate, true, true),
        (modulate, (SELECT_FIRST, [CURRENT, DIFFUSE, CURRENT]), true, true),
        (modulate, (MODULATE, [CURRENT, DIFFUSE, TEXTURE]), true, false),
        (modulate, (SELECT_SECOND, [CURRENT, TEXTURE, CURRENT]), true, false),
    ] {
        let stage = stage(color, alpha, textured.then(texture));
        assert_eq!(Modulate::of(&[step(&stage)]).is_some(), taken, "{color:?} {alpha:?} {textured}");
        assert!(Modulate::of(&[step(&stage), step(&stage)]).is_none());
    }
}

#[test]
fn a_stage_selecting_a_plain_color_needs_no_decoding() {
    let select = |from| (SELECT_FIRST, [CURRENT, from, CURRENT]);
    for (color, alpha, taken) in [
        (select(DIFFUSE), select(CURRENT), true),
        (select(CURRENT), select(DIFFUSE), true),
        (select(FACTOR), select(FACTOR), true),
        (select(TEXTURE), select(DIFFUSE), false),
        (select(DIFFUSE), select(TEXTURE), false),
        ((SELECT_SECOND, [CURRENT, DIFFUSE, DIFFUSE]), select(DIFFUSE), false),
        ((MODULATE, [CURRENT, DIFFUSE, CURRENT]), select(DIFFUSE), false),
    ] {
        let stage = stage(color, alpha, None);
        assert_eq!(Unsampled::of(&[step(&stage)]).is_some(), taken, "{color:?} {alpha:?}");
        assert!(Unsampled::of(&[step(&stage), step(&stage)]).is_none());
    }
}

proptest! {
    /// 段を順に重ねる手順の一段目と同じ値。CURRENT は段の前の頂点の色で、`bounded` ならそれを止めてから読む。
    #[test]
    fn the_direct_color_is_what_the_stage_combines(texel in any::<[u8; 4]>(), vertex in prop::array::uniform4(-0.5f32..1.5), bounded in any::<bool>(), operation in prop::sample::select(vec![SELECT_FIRST, MODULATE]), color in prop::sample::select(vec![DIFFUSE, CURRENT]), own in prop::sample::select(vec![DIFFUSE, CURRENT]), form in 0..3) {
        let texel = texel.map(|value| f32::from(value) / 255.0);
        let alpha = match form {
            0 => (SELECT_FIRST, [CURRENT, TEXTURE, CURRENT]),
            1 => (SELECT_FIRST, [CURRENT, own, CURRENT]),
            _ => (MODULATE, [CURRENT, TEXTURE, own]),
        };
        let stage = stage((operation, [CURRENT, TEXTURE, color]), alpha, Some(texture()));
        let direct = Modulate::of(&[step(&stage)]).unwrap();
        let before = if bounded { vertex.map(|value| value.clamp(0.0, 1.0)) } else { vertex };
        let registers = Registers { diffuse: vertex, specular: [0.0; 4], shines: false, current: before, temp: [0.0; 4], texel: Some(texel), factor: [0.0; 4] };
        let general = step(&stage).combined(&registers, Opacity::Combined);
        let made = direct.modulated(texel, vertex, bounded);
        prop_assert_eq!(made.map(f32::to_bits), general.map(f32::to_bits));
    }
}

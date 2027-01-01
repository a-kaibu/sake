//! HAL の装置で XYZ の頂点を変換する空間: 行列、光、材料、頂点の霧。
//!
//! 状態の番号と意味は Direct3D 8 の装置と同じ。実機 (guest/d3d7halxf.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::fixed3d::{FogMode, Haze, Layout, Light, Lighting, Source, Space};

use crate::lamps::Lamp;

/// 装置の持つ、変換と照明の値。
#[derive(Clone, Copy, Debug)]
pub struct Rig<'a> {
    /// D3DTRANSFORMSTATE の番号の順の行列の語。
    pub transforms: &'a [[u32; 16]; 7],
    /// D3DMATERIAL7 の語。
    pub material: &'a [u32; 17],
    /// 据えた光。
    pub lamps: &'a [Lamp],
}

/// 番号 `code` (D3DFOGMODE) の霧の割合の決め方。0 は頂点の反射の色のアルファ。
///
/// # 契約
/// - 拒む: 0 から 3 でなければ `None`
/// - 後: 番号の決め方 @test(sake_ddraw_core::hal::space::tests::the_space_follows_the_states)
#[must_use]
pub fn fog_mode(states: &[u32], code: u32) -> Option<FogMode> {
    let value = |index: usize| f32::from_bits(states.get(index).copied().absent(Absent::PastEnd, 0));
    Some(match code {
        0 => FogMode::Vertex,
        1 => FogMode::Exponential { density: value(38), squared: false },
        2 => FogMode::Exponential { density: value(38), squared: true },
        3 => FogMode::Linear { start: value(36), end: value(37) },
        _ => return None,
    })
}

/// レンダーステート `states` と `rig` から、形 `layout` の頂点の変換する空間を組む。
///
/// # 契約
/// - 拒む: 測っていない霧の番号、色の源、光の種類なら `None`
/// - 後: 今の行列と、灯した光と頂点の霧 @test(sake_ddraw_core::hal::space::tests::the_space_follows_the_states) @test(sake::guests d3d7halxf::the_default_host_matches_windows)
#[must_use]
pub fn space(states: &[u32], rig: Rig<'_>, layout: Layout) -> Option<Space> {
    const WORLD: usize = 1;
    const VIEW: usize = 2;
    const PROJECTION: usize = 3;
    let word = |index: usize| states.get(index).copied().absent(Absent::PastEnd, 0);
    let matrix = |kind: usize| rig.transforms.get(kind).map(|words| words.map(f32::from_bits));
    let view = matrix(VIEW)?;
    let light = if word(137) == 0 {
        None
    } else {
        let color = |at: usize| std::array::from_fn(|lane| f32::from_bits(rig.material.get(at.saturating_add(lane)).copied().absent(Absent::PastEnd, 0)));
        let source = |index: usize| if word(141) == 0 { Some(Source::Material) } else { Source::of(word(index)) };
        let mut lit: Vec<&Lamp> = rig.lamps.iter().filter(|(_, _, on)| *on).collect();
        lit.sort_by_key(|(number, _, _)| *number);
        let [.., power] = *rig.material;
        Some(Lighting {
            lights: lit.into_iter().map(|(_, words, _)| Light::of(words, &view)).collect::<Option<_>>()?,
            colors: [(color(0), layout.held(source(145)?)), (color(8), layout.held(source(146)?)), (color(4), layout.held(source(147)?)), (color(12), layout.held(source(148)?))],
            power: f32::from_bits(power),
            ambient: word(139),
            shines: word(29) != 0,
        })
    };
    let vertex = word(140);
    Some(Space {
        worlds: vec![matrix(WORLD)?],
        view,
        projection: matrix(PROJECTION)?,
        local: word(142) != 0,
        unit: word(143) != 0,
        light,
        haze: if word(28) != 0 && vertex != 0 { Some(Haze { mode: fog_mode(states, vertex)?, range: word(48) != 0 }) } else { None },
        planes: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn the_space_follows_the_states(lighting: bool, fog in 0..5u32, vertex: bool, code in 0..6u32) {
            let mut states = [0_u32; 256];
            states[137] = u32::from(lighting);
            states[28] = 1;
            states[140] = fog;
            let rig = Rig { transforms: &[[0; 16]; 7], material: &[0; 17], lamps: &[(0, [0; 26], false)] };
            let Some(layout) = Layout::of(if vertex { 0x12 } else { 0x42 }) else { return Ok(()) };
            let made = space(&states, rig, layout);
            prop_assert_eq!(made.is_some(), fog <= 3);
            if let Some(made) = made {
                prop_assert_eq!(made.light.is_some(), lighting);
                prop_assert_eq!(made.haze.is_some(), fog != 0);
            }
            prop_assert_eq!(fog_mode(&states, code).is_some(), code <= 3);
        }
    }
}

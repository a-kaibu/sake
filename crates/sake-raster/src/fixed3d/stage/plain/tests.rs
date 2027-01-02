use proptest::prelude::*;

use super::*;
use crate::fixed3d::CoordinateCodes;
use crate::fixed3d::format::Format;
use crate::fixed3d::generation::Generation;
use crate::fixed3d::plane::Even;
use crate::fixed3d::texture::{Address, Body, Filter, Level, Texture};
use crate::fixed3d::vertex::Values;

/// D3DTA の番号。
const DIFFUSE: u32 = 0;
const CURRENT: u32 = 1;
const TEXTURE: u32 = 2;
/// D3DTOP の番号。
const DISABLE: u32 = 1;
const SELECT_FIRST: u32 = 2;
const MODULATE: u32 = 4;

fn stage(color: (u32, [u32; 3]), alpha: (u32, [u32; 3]), texture: Option<Texture<'_>>) -> Stage<'_> {
    let coordinates = Coordinates::of(CoordinateCodes { index: 0, flags: 0 }, [0.0; 16]).unwrap();
    Stage::new(color, alpha, texture, coordinates, ([0.0; 4], [0.0; 2])).unwrap()
}

proptest! {
    /// 段を順に重ねる手順 ([`Chain::direct`] を外したもの) と同じ色。
    #[test]
    fn the_plain_forms_give_the_colors_of_the_chain(
        texels in prop::array::uniform16(any::<u8>()),
        diffuse in prop::array::uniform4(-0.5f32..1.5),
        at in prop::array::uniform2(-2.0f32..2.0),
        textured in any::<bool>(),
        alpha in 0..3,
    ) {
        let level = Level { width: 2, height: 2, pitch: 8, texels: &texels };
        let texture = Texture { level, smaller: Vec::new(), format: Format::of(21).unwrap(), palette: &[], address: [Address::Wrap; 2], border: 0, filter: Filter::Linear, mips: None, body: Body::Flat, subtexel: Generation::Eight, key: None };
        let alpha = match alpha {
            0 => (SELECT_FIRST, [CURRENT, TEXTURE, CURRENT]),
            1 => (SELECT_FIRST, [CURRENT, DIFFUSE, CURRENT]),
            _ => (MODULATE, [CURRENT, TEXTURE, CURRENT]),
        };
        let off = || stage((DISABLE, [CURRENT; 3]), (DISABLE, [CURRENT; 3]), None);
        let mut stages = [off(), off(), off(), off(), off(), off(), off(), off()];
        if textured {
            let [first, ..] = &mut stages;
            *first = stage((MODULATE, [CURRENT, TEXTURE, CURRENT]), alpha, Some(texture));
        }
        let chain = Chain::new(&stages, [0.0; 4], false, false);
        let [u, v] = at;
        let [red, green, blue, opacity] = diffuse;
        let input = Even(Values::new((0.0, 1.0), 1.0, ([red, green, blue, opacity], [0.0; 4]), [[u, v, 1.0, 0.0, 1.0]; STAGES]));
        let mut general = chain.clone();
        general.direct = None;
        let expected = general.color(&input).unwrap().color;
        let made = match chain.plain() {
            Some(Plain::Diffuse) => input.diffuse(),
            Some(Plain::Modulated(modulated)) => {
                let (index, texture) = modulated.texture();
                modulated.color(texture.linear_sample(input.coordinates(index), modulated.sums()), input.diffuse())
            }
            None => return Err(TestCaseError::fail("形に解ける段の並び")),
        };
        prop_assert_eq!(made.map(f32::to_bits), expected.map(f32::to_bits));
    }
}

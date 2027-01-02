use proptest::prelude::*;

use super::*;
use super::super::modulate::tests::stage;
use crate::fixed3d::format::Format;
use crate::fixed3d::generation::Generation;
use crate::fixed3d::plane::Even;
use crate::fixed3d::program::{CONSTANTS, Fetch, Issue, Modifier, Operand, Operation, PixelProgram, Register, Scale, Step};
use crate::fixed3d::texture::{Address, Body, Filter, Level, Texture};
use crate::fixed3d::vertex::Values;

/// D3DTA の番号。
const DIFFUSE: u32 = 0;
const CURRENT: u32 = 1;
const TEXTURE: u32 = 2;
const FACTOR: u32 = 3;
/// D3DTOP の番号。
const DISABLE: u32 = 1;
const SELECT_FIRST: u32 = 2;
const MODULATE: u32 = 4;

proptest! {
    /// 段を順に重ねる手順 ([`Chain::direct`] を外したもの) と同じ色。
    #[test]
    fn the_plain_forms_give_the_colors_of_the_chain(
        texels in prop::array::uniform16(any::<u8>()),
        diffuse in prop::array::uniform4(-0.5f32..1.5),
        at in prop::array::uniform2(-2.0f32..2.0),
        textured in any::<bool>(),
        alpha in 0..3,
        texel_only in any::<bool>(),
        selected in prop::array::uniform2(prop::sample::select(vec![DIFFUSE, CURRENT, FACTOR])),
        factor in prop::array::uniform4(0.0f32..1.0),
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
        let [first, ..] = &mut stages;
        if textured {
            let color = if texel_only { SELECT_FIRST } else { MODULATE };
            *first = stage((color, [CURRENT, TEXTURE, CURRENT]), alpha, Some(texture));
        } else if texel_only {
            let [color, own] = selected;
            *first = stage((SELECT_FIRST, [CURRENT, color, CURRENT]), (SELECT_FIRST, [CURRENT, own, CURRENT]), None);
        }
        let chain = Chain::new(&stages, factor, false, false);
        let [u, v] = at;
        let [red, green, blue, opacity] = diffuse;
        let input = Even(Values::new((0.0, 1.0), 1.0, ([red, green, blue, opacity], [0.0; 4]), [[u, v, 1.0, 0.0, 1.0]; STAGES]));
        let mut general = chain.clone();
        general.direct = None;
        let expected = general.color(&input).unwrap().color;
        let made = match chain.plain() {
            Some(Plain::Vertex(shaded)) => shaded.color(input.diffuse()),
            Some(Plain::Modulated(modulated)) => {
                let (index, texture) = modulated.texture();
                modulated.color(texture.linear_sample(input.coordinates(index), modulated.sums()), input.diffuse())
            }
            None => return Err(TestCaseError::fail("形に解ける段の並び")),
        };
        prop_assert_eq!(made.map(f32::to_bits), expected.map(f32::to_bits));
    }
}

proptest! {
    /// `tex t0; mul r0, t0, v0` の命令を解読する手順と同じ色。
    #[test]
    fn the_plain_forms_give_the_colors_of_the_program(
        texels in prop::array::uniform16(any::<u8>()),
        diffuse in prop::array::uniform4(-0.5f32..1.5),
        at in prop::array::uniform2(-2.0f32..2.0),
        swapped in any::<bool>(),
        saturate in any::<bool>(),
    ) {
        let level = Level { width: 2, height: 2, pitch: 8, texels: &texels };
        let texture = Texture { level, smaller: Vec::new(), format: Format::of(21).unwrap(), palette: &[], address: [Address::Wrap; 2], border: 0, filter: Filter::Linear, mips: None, body: Body::Flat, subtexel: Generation::Eight, key: None };
        let off = || stage((DISABLE, [CURRENT; 3]), (DISABLE, [CURRENT; 3]), None);
        let mut stages = [off(), off(), off(), off(), off(), off(), off(), off()];
        let [first, ..] = &mut stages;
        *first = stage((DISABLE, [CURRENT; 3]), (DISABLE, [CURRENT; 3]), Some(texture));
        let operand = |register| Operand { register, replicate: None, modifier: Modifier::Plain };
        let (one, two) = (operand(Register::Texture(0)), operand(Register::Color(0)));
        let operation = if swapped { Operation::Multiply(two, one) } else { Operation::Multiply(one, two) };
        let step = Step { operation, to: Register::Temp(0), mask: 0xF, saturate, scale: Scale::One };
        let program = PixelProgram { fetches: vec![Fetch::Sample { to: Register::Texture(0), stage: 0 }], steps: vec![Issue { first: step, second: None }], ..PixelProgram::default() };
        let constants = [[0.0; 4]; CONSTANTS];
        let chain = Chain::shaded(&stages, &program, &constants);
        let [u, v] = at;
        let [red, green, blue, opacity] = diffuse;
        let input = Even(Values::new((0.0, 1.0), 1.0, ([red, green, blue, opacity], [0.0; 4]), [[u, v, 1.0, 0.0, 1.0]; STAGES]));
        let expected = chain.color(&input).unwrap().color;
        let Some(Plain::Modulated(modulated)) = chain.plain() else { return Err(TestCaseError::fail("形に解けるプログラム")) };
        let (index, texture) = modulated.texture();
        let made = modulated.color(texture.linear_sample(input.coordinates(index), modulated.sums()), input.diffuse());
        prop_assert_eq!(made.map(f32::to_bits), expected.map(f32::to_bits));
    }
}

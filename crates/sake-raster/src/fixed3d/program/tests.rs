use proptest::prelude::*;

use super::{CONSTANTS, Fetch, Inputs, Issue, Lookup, Modifier, Operand, Operation, PixelProgram, Place, Register, Scale, Step};
use crate::fixed3d::color::Rgba;

/// どの段も同じ座標で、テクスチャの色は 0。
struct Flat([f32; 3]);

impl Inputs for Flat {
    fn coordinates(&self, _stage: usize) -> [f32; 3] {
        self.0
    }

    fn raw(&self, _set: usize) -> [f32; 4] {
        let [u, v, w] = self.0;
        [u, v, w, 1.0]
    }

    fn sample(&self, _stage: usize, _place: Place) -> Rgba {
        [0.0; 4]
    }

    fn bump(&self, _stage: usize) -> ([f32; 4], [f32; 2]) {
        ([0.0; 4], [0.0; 2])
    }
}

/// `operation` の答えを r0 の `mask` の成分に書く一つの命令のプログラムの画素の色。
fn run(operation: Operation, mask: u8, constants: &[[f32; 4]; CONSTANTS]) -> [f32; 4] {
    let program = PixelProgram { steps: vec![Issue { first: Step { operation, to: Register::Temp(0), mask, saturate: false, scale: Scale::One }, second: None }], ..PixelProgram::default() };
    program.run([[0.0; 4]; 2], constants, &Flat([0.0; 3])).unwrap_or([f32::NAN; 4])
}

const fn constant(index: usize) -> Operand {
    Operand { register: Register::Constant(index), replicate: None, modifier: Modifier::Plain }
}

#[test]
fn constants_are_read_from_minus_one_to_one() {
    let mut constants = [[0.0; 4]; CONSTANTS];
    constants[0] = [4.0; 4];
    constants[1] = [-4.0; 4];
    // 4 - 4 ではなく、1 + (-1)。
    constants[2] = [0.5; 4];
    let sum = run(Operation::MultiplyAdd(constant(0), constant(2), constant(1)), 0xF, &constants);
    assert_eq!(sum, [0.0; 4]);
}

#[test]
fn a_negative_coordinate_kills_the_pixel() {
    let program = PixelProgram { fetches: vec![Fetch::Kill { stage: 0 }], ..PixelProgram::default() };
    let at = |u: f32| program.run([[0.0; 4]; 2], &[[0.0; 4]; CONSTANTS], &Flat([u, 0.0, 0.0]));
    assert_eq!(at(-0.5), None);
    assert_eq!(at(0.0), Some([0.0; 4]));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn only_masked_lanes_are_written_and_the_color_stays_in_range(mask in 0..16_u8, value in prop::array::uniform4(-3.0..3.0_f32)) {
        let mut constants = [[0.0; 4]; CONSTANTS];
        constants[0] = value;
        let color = run(Operation::Move(constant(0)), mask, &constants);
        for (lane, (got, held)) in color.into_iter().zip(value).enumerate() {
            let expected = if mask >> lane & 1 == 0 { 0.0 } else { held.clamp(0.0, 1.0) };
            prop_assert!((got - expected).abs() < f32::EPSILON);
        }
    }
}

#[test]
fn a_color_that_is_read_again_is_not_floored() {
    let moved = Operation::Move(Operand { register: Register::Texture(1), replicate: None, modifier: Modifier::Plain });
    let copy = Issue { first: Step { operation: moved, to: Register::Temp(0), mask: 15, saturate: false, scale: Scale::One }, second: None };
    let sample = Fetch::Sample { to: Register::Texture(0), stage: 0 };
    let source = Operand { register: Register::Texture(0), replicate: None, modifier: Modifier::Plain };
    let read = Fetch::Dependent { to: Register::Texture(1), stage: 1, source, lookup: Lookup::Bump { lit: false } };
    let program = PixelProgram { fetches: vec![sample, read], steps: vec![copy], ..PixelProgram::default() };
    assert_eq!((program.selects(0), program.selects(1)), (false, true));
    let lit = Fetch::Dependent { to: Register::Texture(1), stage: 1, source, lookup: Lookup::Bump { lit: true } };
    let program = PixelProgram { fetches: vec![sample, lit], ..program };
    assert!(!program.selects(1));
}

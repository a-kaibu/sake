use proptest::prelude::*;

use super::{CONSTANTS, Fetch, Issue, Modifier, Operand, Operation, PixelProgram, Register, Scale, Step};

/// `operation` の答えを r0 の `mask` の成分に書く一つの命令のプログラムの画素の色。
fn run(operation: Operation, mask: u8, constants: &[[f32; 4]; CONSTANTS]) -> [f32; 4] {
    let program = PixelProgram { steps: vec![Issue { first: Step { operation, to: Register::Temp(0), mask, saturate: false, scale: Scale::One }, second: None }], ..PixelProgram::default() };
    program.run([[0.0; 4]; 2], constants, |_stage| [0.0; 4], |_stage| [0.0; 2]).unwrap_or([f32::NAN; 4])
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
    let at = |u: f32| program.run([[0.0; 4]; 2], &[[0.0; 4]; CONSTANTS], |_stage| [0.0; 4], move |_stage| [u, 0.0]);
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

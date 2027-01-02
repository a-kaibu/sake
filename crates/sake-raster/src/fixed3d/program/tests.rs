use proptest::prelude::*;

use super::{CONSTANTS, Fetch, Inputs, Issue, Lookup, Modifier, Operand, Operation, Phase, PixelProgram, Place, Register, SAMPLERS, Scale, Step};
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

    fn sample(&self, _phase: usize, _stage: usize, _place: Place) -> Rgba {
        [0.0; 4]
    }

    fn bump(&self, _stage: usize) -> ([f32; 4], [f32; 2]) {
        ([0.0; 4], [0.0; 2])
    }
}

/// `operation` の答えを r0 の `mask` の成分に書く一つの命令のプログラムの画素の色。
fn run(operation: Operation, mask: u8, constants: &[[f32; 4]; CONSTANTS]) -> [f32; 4] {
    let program = PixelProgram { steps: vec![Issue { first: Step { operation, to: Register::Temp(0), mask, saturate: false, scale: Scale::One }, second: None }], ..PixelProgram::default() };
    program.run([[0.0; 4]; 2], &program.held(constants), &Flat([0.0; 3])).map_or([f32::NAN; 4], |shade| shade.color)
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
    let at = |u: f32| program.run([[0.0; 4]; 2], &program.held(&[[0.0; 4]; CONSTANTS]), &Flat([u, 0.0, 0.0])).map(|shade| shade.color);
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

/// t#/r# の `from` の成分を `mask` に `operation` で書く一つの命令。
fn issue(operation: Operation, to: usize, mask: u8) -> Issue {
    Issue { first: Step { operation, to: Register::Temp(to), mask, saturate: false, scale: Scale::One }, second: None }
}

fn whole(register: Register) -> Operand {
    Operand { register, replicate: None, modifier: Modifier::Plain }
}

#[test]
fn a_color_that_is_read_again_is_not_floored() {
    let copy = issue(Operation::Move(whole(Register::Texture(1))), 0, 15);
    let sample = Fetch::Sample { to: Register::Texture(0), stage: 0 };
    let source = whole(Register::Texture(0));
    let read = Fetch::Dependent { to: Register::Texture(1), stage: 1, source, lookup: Lookup::Bump { lit: false } };
    let program = PixelProgram { fetches: vec![sample, read], steps: vec![copy], ..PixelProgram::default() };
    assert_eq!(program.kept()[0][..2], [15, 0]);
    let lit = Fetch::Dependent { to: Register::Texture(1), stage: 1, source, lookup: Lookup::Bump { lit: true } };
    let program = PixelProgram { fetches: vec![sample, lit], ..program };
    assert_eq!(program.kept()[0][1], 15);
}

#[test]
fn only_the_lanes_that_arithmetic_reads_through_moves_are_kept() {
    let fetches = vec![Fetch::Sample { to: Register::Texture(0), stage: 0 }];
    let copy = issue(Operation::Move(whole(Register::Texture(0))), 0, 15);
    let alpha = issue(Operation::Multiply(whole(Register::Temp(0)), constant(0)), 0, 8);
    let unread = issue(Operation::Add(whole(Register::Texture(0)), constant(0)), 1, 15);
    let program = |steps| PixelProgram { fetches: fetches.clone(), steps, ..PixelProgram::default() };
    assert_eq!(program(vec![copy]).kept()[0][0], 0);
    assert_eq!(program(vec![copy, alpha]).kept()[0][0], 8);
    assert_eq!(program(vec![copy, unread]).kept()[0][0], 0);
}

proptest! {
    #[test]
    fn moves_alone_keep_nothing_and_arithmetic_keeps_only_what_is_written(mask in 0..16_u8, lane in 0..4_usize) {
        let fetches = vec![Fetch::Sample { to: Register::Texture(0), stage: 0 }];
        let read = Operand { replicate: Some(lane), ..whole(Register::Texture(0)) };
        let moved = PixelProgram { fetches: fetches.clone(), steps: vec![issue(Operation::Move(read), 0, mask)], ..PixelProgram::default() };
        prop_assert_eq!(moved.kept(), [[0; SAMPLERS]; 2]);
        let added = PixelProgram { fetches, steps: vec![issue(Operation::Add(read, constant(0)), 0, mask)], ..PixelProgram::default() };
        let expected = if mask == 0 { 0 } else { 1 << lane };
        prop_assert_eq!(added.kept()[0][0], expected);
    }
}

#[test]
fn only_temporaries_and_textures_have_a_slot() {
    let (mut temps, mut textures) = ([1, 2], [3]);
    for (register, expected) in [(Register::Temp(1), Some(2)), (Register::Texture(0), Some(3)), (Register::Texture(1), None), (Register::Color(0), None), (Register::Constant(0), None)] {
        assert_eq!(register.slot(&mut temps, &mut textures).copied(), expected);
    }
}

proptest! {
    #[test]
    fn a_written_depth_is_the_ratio_and_one_over_zero(over in -1.0..1.0_f32, under in prop_oneof![Just(0.0_f32), -1.0..1.0_f32]) {
        let held = |lane: usize| {
            let step = Step { operation: Operation::Move(constant(lane)), to: Register::Temp(5), mask: 1 << lane, saturate: false, scale: Scale::One };
            Issue { first: step, second: None }
        };
        let opaque = issue(Operation::Move(constant(2)), 0, 15);
        let mut constants = [[0.0; 4]; CONSTANTS];
        constants[0] = [over; 4];
        constants[1] = [under; 4];
        let later = Phase { fetches: vec![Fetch::DepthRatio(5)], steps: vec![opaque] };
        let program = PixelProgram { steps: vec![held(0), held(1)], later, ..PixelProgram::default() };
        prop_assert!(program.deepens());
        let depth = program.run([[0.0; 4]; 2], &program.held(&constants), &Flat([0.0; 3])).and_then(|shade| shade.depth);
        let expected = if under == 0.0 { 1.0 } else { over / under };
        prop_assert!(depth.is_some_and(|depth| depth.total_cmp(&expected).is_eq()));
    }
}

proptest::proptest! {
    /// 立方体を読めるのは、段の座標か三つの内積の向きで読む命令だけ。他の段の命令は効かない。
    #[test]
    fn a_cube_is_read_only_by_directions(stage in 0_usize..6, other in 0_usize..6, at in 0_usize..6) {
        use super::{Fetch, Lookup, PixelProgram, Register};
        let lookups = [Lookup::Rows3, Lookup::Viewed, Lookup::Mirrored(0), Lookup::AlphaRed, Lookup::Rows2, Lookup::DotAlong];
        let lookup = lookups.get(at).copied().unwrap_or(Lookup::Rows3);
        let program = PixelProgram { fetches: vec![Fetch::Dependent { to: Register::Texture(other), stage: other, source: super::Operand { register: Register::Texture(0), replicate: None, modifier: super::Modifier::Plain }, lookup }], ..PixelProgram::default() };
        proptest::prop_assert_eq!(program.reads_directions(stage), stage != other || at < 3);
    }

    /// 前の段の値から座標を作る命令が読む段は、段の座標そのままで読む段ではない。
    #[test]
    fn a_stage_samples_its_own_coordinates_unless_it_depends(stage in 0_usize..6, other in 0_usize..6) {
        use super::{Fetch, Lookup, PixelProgram, Register};
        let fetch = Fetch::Dependent { to: Register::Texture(other), stage: other, source: super::Operand { register: Register::Texture(0), replicate: None, modifier: super::Modifier::Plain }, lookup: Lookup::Rows3 };
        let program = PixelProgram { fetches: vec![fetch], ..PixelProgram::default() };
        proptest::prop_assert_eq!(program.samples_its_own(stage), stage != other);
    }
}

proptest! {
    #[test]
    fn the_held_constants_are_the_defined_ones_over_the_given_ones_bounded(
        given in prop::array::uniform8(prop::array::uniform4(-3.0f32..3.0)),
        defined in prop::collection::vec((0usize..CONSTANTS + 2, prop::array::uniform4(-3.0f32..3.0)), 0..6),
    ) {
        let program = PixelProgram { defined: defined.clone(), ..PixelProgram::default() };
        let held = program.held(&given);
        for (index, value) in held.0.iter().enumerate() {
            let source = defined.iter().rev().find(|(at, _)| *at == index).map_or(given[index], |(_, value)| *value);
            prop_assert_eq!(value.map(f32::to_bits), source.map(|part| if part < -1.0 { -1.0 } else if part > 1.0 { 1.0 } else { part }).map(f32::to_bits));
        }
    }
}

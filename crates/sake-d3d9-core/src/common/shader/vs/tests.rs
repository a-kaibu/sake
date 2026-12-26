use super::{CONSTANTS, Fault, INPUTS, Outputs, Program};
use crate::common::shader::Value;
use proptest::prelude::*;

const VERSION: u32 = 0xFFFE_0101;
const END: u32 = 0x0000_FFFF;
/// oPos へ v0 を写す命令。
const POSITION: [u32; 3] = [1, 0xC00F_0000, 0x90E4_0000];

fn dest(kind: u32, index: u32, mask: u32) -> u32 {
    0x8000_0000 | kind.saturating_mul(1 << 28) | (mask << 16) | index
}

fn source(kind: u32, index: u32, swizzle: [u32; 4], negate: bool) -> u32 {
    let [x, y, z, w] = swizzle;
    0x8000_0000 | kind.saturating_mul(1 << 28) | (u32::from(negate) << 24) | (x << 16) | (y << 18) | (z << 20) | (w << 22) | index
}

fn program(body: &[u32]) -> Result<Program, Fault> {
    let words: Vec<u32> = std::iter::once(VERSION).chain(POSITION).chain(body.iter().copied()).chain(std::iter::once(END)).collect();
    Program::parse(&words, 0xF)
}

fn run(body: &[u32], v1: Value, c0: Value) -> Outputs {
    let mut inputs = [[0.0; 4]; INPUTS];
    inputs[1] = v1;
    let mut constants = [[0.0; 4]; CONSTANTS];
    constants[0] = c0;
    program(body).unwrap().run(&inputs, &constants).unwrap()
}

const COLOR: u32 = 5;
const INPUT: u32 = 1;
const CONSTANT: u32 = 2;
const TEMP: u32 = 0;
const IDENTITY: [u32; 4] = [0, 1, 2, 3];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 書き先の成分の組と、並べ替えと、符号の反転を、成分ごとに数えたものと比べる。
    #[test]
    fn mov_follows_the_mask_swizzle_and_sign(values in any::<[u32; 4]>(), swizzle in [0_u32..4, 0_u32..4, 0_u32..4, 0_u32..4], mask in 1_u32..16, negate in any::<bool>()) {
        let input = values.map(f32::from_bits);
        let got = run(&[1, dest(COLOR, 0, mask), source(INPUT, 1, swizzle, negate)], input, [0.0; 4]).colors[0];
        for lane in 0..4_usize {
            let written = mask >> lane & 1 != 0;
            let from = values[usize::try_from(swizzle[lane]).unwrap()];
            let want = match (written, negate) {
                (false, _) => 0,
                (true, false) => from,
                (true, true) => from ^ 0x8000_0000,
            };
            prop_assert_eq!(got.value[lane].to_bits(), want);
        }
        prop_assert_eq!(u32::from(got.written), mask);
    }

    /// add・mul・min・max・slt・sge は、有限の値では成分ごとの素直な計算。
    #[test]
    fn componentwise_operations_match_plain_arithmetic(a in [-1.0e3_f32..1.0e3, -1.0e3_f32..1.0e3, -1.0e3_f32..1.0e3, -1.0e3_f32..1.0e3], b in [-1.0e3_f32..1.0e3, -1.0e3_f32..1.0e3, -1.0e3_f32..1.0e3, -1.0e3_f32..1.0e3]) {
        type Plain = fn(f32, f32) -> f32;
        let operations: [(u32, Plain); 6] = [(2, |a, b| a + b), (5, |a, b| a * b), (10, f32::min), (11, f32::max), (12, |a, b| f32::from(u8::from(a < b))), (13, |a, b| f32::from(u8::from(a >= b)))];
        for (code, plain) in operations {
            let got = run(&[code, dest(COLOR, 0, 0xF), source(INPUT, 1, IDENTITY, false), source(CONSTANT, 0, IDENTITY, false)], a, b).colors[0].value;
            for lane in 0..4 {
                prop_assert_eq!(got[lane].to_bits(), plain(a[lane], b[lane]).to_bits());
            }
        }
    }

    /// dp3 と dp4 は、成分が小さな整数なら整数の内積と同じ。
    #[test]
    fn dot_products_match_integer_sums(a in [-100_i16..100, -100_i16..100, -100_i16..100, -100_i16..100], b in [-100_i16..100, -100_i16..100, -100_i16..100, -100_i16..100]) {
        for (code, width) in [(8, 3), (9, 4)] {
            let got = run(&[code, dest(COLOR, 0, 0xF), source(INPUT, 1, IDENTITY, false), source(CONSTANT, 0, IDENTITY, false)], a.map(f32::from), b.map(f32::from)).colors[0].value;
            let want: i32 = a.iter().zip(&b).take(width).map(|(a, b)| i32::from(*a).saturating_mul(i32::from(*b))).sum();
            prop_assert_eq!(got.map(f64::from), [f64::from(want); 4]);
        }
    }

    /// どんな語の列を読んでも止まらない。
    #[test]
    fn parsing_never_stops(words in proptest::collection::vec(any::<u32>(), 0..16), inputs in any::<u32>()) {
        let words: Vec<u32> = std::iter::once(VERSION).chain(words).collect();
        let _answer = Program::parse(&words, inputs);
    }
}

#[test]
fn rejects_what_windows_rejects() {
    let input = source(INPUT, 1, IDENTITY, false);
    let temp = source(TEMP, 0, IDENTITY, false);
    let constant = |index| source(CONSTANT, index, IDENTITY, false);
    let invalid: [&[u32]; 8] = [
        &[3, dest(COLOR, 0, 0xF), input, constant(0)],
        &[2, dest(COLOR, 0, 0xF), constant(0), constant(1)],
        &[2, dest(COLOR, 0, 0xF), input, source(INPUT, 2, IDENTITY, false)],
        &[1, dest(COLOR, 0, 0xF), temp],
        &[19, dest(COLOR, 0, 0xF), input],
        &[81, dest(CONSTANT, 0, 0xF), 0, 0, 0, 0],
        &[1, dest(COLOR, 0, 0xF), source(CONSTANT, 0x2000, IDENTITY, false)],
        &[1, dest(TEMP, 0, 0x1), input, 1, dest(COLOR, 0, 0xF), temp],
    ];
    for body in invalid {
        assert_eq!(program(body).err(), Some(Fault::Invalid), "{body:x?}");
    }
    assert!(program(&[2, dest(COLOR, 0, 0xF), constant(1), constant(1)]).is_ok());
    // 一部の成分だけ書いた一時レジスターは、使う成分が書いてあれば読める (実機の guest/d3d8vsout.golden の 12 から 17 番)。
    let replicate = source(TEMP, 0, [0; 4], false);
    let accepted: [&[u32]; 3] = [
        &[1, dest(TEMP, 0, 0x1), input, 1, dest(COLOR, 0, 0x1), temp],
        &[1, dest(TEMP, 0, 0x7), input, 8, dest(TEMP, 1, 0xF), temp, temp],
        &[1, dest(TEMP, 0, 0x1), input, 1, dest(TEMP, 1, 0xF), replicate],
    ];
    for body in accepted {
        assert!(program(body).is_ok(), "{body:x?}");
    }
}

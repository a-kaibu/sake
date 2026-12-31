//! 実行器の Wasm の積和 (`f32x4.relaxed_madd`・`f64x2.relaxed_madd`) が、一度だけ丸めるかを確かめる module。
//!
//! 仕様はどちらでもよいとするので、翻訳が使うのは、この module が 1 を返した実行器だけ ([`sake_ssa::Rounding::Fused`])。他は
//! 誤差の無い変形で組み立てる。比べる値は、一度丸めと二度丸めで答えが分かれる普通の値・非正規化数・途中の桁あふれと、0 の符号、
//! NaN。

use sake_arm64::fp::{Control, Env, Precision, Status, multiply_add};
use sake_isa::Operands;
use sake_num::len64;
use wasm_encoder::{CodeSection, ConstExpr, DataSection, ExportKind, ExportSection, Function, FunctionSection, Instruction, MemArg, MemArgTarget, MemorySection, MemoryType, Module, TypeSection, ValType};

/// 実行器の積和の丸め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultiplyAdd {
    /// [`module`] が 1 を返した: 一度だけ丸める。
    Once,
    /// 一度だけ丸めると確かめられていない (二度丸める、確かめる module を読み込めない)。
    Unproven,
}

impl MultiplyAdd {
    /// [`module`] の export の答えから。
    ///
    /// # 契約
    /// - 後: 1 なら [`MultiplyAdd::Once`]、他は [`MultiplyAdd::Unproven`] @test(wasmi_multiply_adds_fuse)
    #[must_use]
    pub const fn answered(answer: i32) -> MultiplyAdd {
        if answer == 1 { MultiplyAdd::Once } else { MultiplyAdd::Unproven }
    }
}

/// export する関数の名前: 一度だけ丸めるなら 1。
pub const EXPORT: &str = "fused";

/// 単精度の四つの欄の `a`・`b`・`c` (欄は左から下位)。欄ごとに次の計算。
///
/// - (1 + 2^-13)^2 - (1 + 2^-12) は一度丸めなら 2^-26、二度丸めなら 0。
/// - 2^-75 × 2^-75 + 2^-149: 積が非正規化数の下に落ちる。
/// - 2^127 × 2 - 2^127: 積だけが溢れる。
/// - -0 × 1 + -0 は -0。
const SINGLES: [[u64; 4]; 3] = [[0x3F80_0400, 0x1A00_0000, 0x7F00_0000, 0x8000_0000], [0x3F80_0400, 0x1A00_0000, 0x4000_0000, 0x3F80_0000], [0xBF80_0800, 0x0000_0001, 0xFF00_0000, 0x8000_0000]];
/// 倍精度の二つの欄の組二つの `a`・`b`・`c`。[`SINGLES`] と同じ四つの計算。
const DOUBLES: [[[u64; 2]; 3]; 2] = [
    [[0x3FF0_0000_0040_0000, 0x1E50_0000_0000_0000], [0x3FF0_0000_0040_0000, 0x1E60_0000_0000_0000], [0xBFF0_0000_0080_0000, 0x0000_0000_0000_0001]],
    [[0x7FE0_0000_0000_0000, 0x8000_0000_0000_0000], [0x4000_0000_0000_0000, 0x3FF0_0000_0000_0000], [0xFFE0_0000_0000_0000, 0x8000_0000_0000_0000]],
];
/// NaN になる単精度の欄の `a`・`b`・`c`: NaN × 1 + 1、∞ × 0 + 1、1 × NaN + 1、0 × -∞ + 1。
const NOT_NUMBERS: [[u64; 4]; 3] = [[0x7FC0_0000, 0x7F80_0000, 0x3F80_0000, 0], [0x3F80_0000, 0, 0x7F80_0001, 0xFF80_0000], [0x3F80_0000, 0x3F80_0000, 0x3F80_0000, 0x3F80_0000]];

/// 参照の軟らかい浮動小数点の答え。
fn expected(precision: Precision, [a, b, c]: [u64; 3]) -> u64 {
    multiply_add(precision, c, Operands { a, b }, &mut Env { control: Control::from_register(0), status: Status::from_register(0) })
}

/// `bits` ビットの欄を下から並べた 128 ビットの値。
fn packed<const N: usize>(lanes: [u64; N], bits: u32) -> u128 {
    lanes.iter().rev().fold(0, |whole, lane| whole.wrapping_shl(bits) | u128::from(*lane))
}

/// 比べる組 `[a, b, c, 答え]` と、積和の命令。
fn checks() -> [([u128; 4], Instruction<'static>); 3] {
    let [a, b, c] = SINGLES;
    let ([a0, a1, a2, a3], [b0, b1, b2, b3], [c0, c1, c2, c3]) = (a, b, c);
    let answers = [[a0, b0, c0], [a1, b1, c1], [a2, b2, c2], [a3, b3, c3]].map(|lane| expected(Precision::Single, lane));
    let pair = |[a, b, c]: [[u64; 2]; 3]| {
        let ([a0, a1], [b0, b1], [c0, c1]) = (a, b, c);
        let answers = [[a0, b0, c0], [a1, b1, c1]].map(|lane| expected(Precision::Double, lane));
        ([packed(a, 64), packed(b, 64), packed(c, 64), packed(answers, 64)], Instruction::F64x2RelaxedMadd)
    };
    let [first, second] = DOUBLES;
    [([packed(a, 32), packed(b, 32), packed(c, 32), packed(answers, 32)], Instruction::F32x4RelaxedMadd), pair(first), pair(second)]
}

/// 確かめる module。export [`EXPORT`] は `() -> i32`。
///
/// # 契約
/// - 後: 全ての組の答えが一度丸めのビットと同じで、NaN の組が NaN のときだけ 1 を返す module @test(wasmi_multiply_adds_fuse) @test(two_roundings_differ_from_one_on_the_probe_values)
#[must_use]
pub fn module() -> Vec<u8> {
    let not_numbers = NOT_NUMBERS.map(|lanes| packed(lanes, 32));
    let mut data = Vec::new();
    let mut code = Function::new([]);
    let load = |code: &mut Function, data: &mut Vec<u8>, value: u128| {
        // 定数を命令にすると実行器が畳みうるので、記憶から読む。
        let at = len64(data.len());
        data.extend_from_slice(&value.to_le_bytes());
        code.instruction(&Instruction::I32Const(0));
        code.instruction(&Instruction::V128Load(MemArg { offset: at, align: 4, target: MemArgTarget::Memory(0), ordering: None }));
    };
    code.instruction(&Instruction::I32Const(1));
    for ([a, b, c, answer], madd) in checks() {
        for value in [a, b, c] {
            load(&mut code, &mut data, value);
        }
        code.instruction(&madd);
        load(&mut code, &mut data, answer);
        code.instruction(&Instruction::I8x16Eq);
        code.instruction(&Instruction::I8x16AllTrue);
        code.instruction(&Instruction::I32And);
    }
    for value in not_numbers {
        load(&mut code, &mut data, value);
    }
    code.instruction(&Instruction::F32x4RelaxedMadd);
    // NaN は自分と等しくない。答えを二度使うので、比べる相手にも同じ値を作る。
    for value in not_numbers {
        load(&mut code, &mut data, value);
    }
    code.instruction(&Instruction::F32x4RelaxedMadd);
    code.instruction(&Instruction::F32x4Ne);
    code.instruction(&Instruction::I32x4AllTrue);
    code.instruction(&Instruction::I32And);
    code.instruction(&Instruction::End);

    let mut types = TypeSection::new();
    types.ty().function([], [ValType::I32]);
    let mut functions = FunctionSection::new();
    functions.function(0);
    let mut memories = MemorySection::new();
    memories.memory(MemoryType { minimum: 1, maximum: Some(1), memory64: false, shared: false, page_size_log2: None });
    let mut exports = ExportSection::new();
    exports.export(EXPORT, ExportKind::Func, 0);
    let mut bodies = CodeSection::new();
    bodies.function(&code);
    let mut segments = DataSection::new();
    segments.active(0, &ConstExpr::i32_const(0), data);
    let mut module = Module::new();
    module.section(&types).section(&functions).section(&memories).section(&exports).section(&bodies).section(&segments);
    module.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// 二度丸めの答えは、どの組でも一度丸めと違う (0 の符号の組の他)。確かめる module はその違いを見る。
    #[test]
    fn two_roundings_differ_from_one_on_the_probe_values() {
        let [a, b, c] = SINGLES;
        for ((a, b), c) in a.iter().zip(&b).zip(&c).take(3) {
            let [x, y, z] = [a, b, c].map(|bits| f32::from_bits(u32::try_from(*bits).unwrap()));
            assert_ne!(u64::from((x * y + z).to_bits()), expected(Precision::Single, [*a, *b, *c]), "{a:x} {b:x} {c:x}");
        }
        let [first, second] = DOUBLES;
        for [a, b, c] in [first, second] {
            for ((a, b), c) in a.iter().zip(&b).zip(&c).take(if a == first[0] { 2 } else { 1 }) {
                let [x, y, z] = [a, b, c].map(|bits| f64::from_bits(*bits));
                assert_ne!((x * y + z).to_bits(), expected(Precision::Double, [*a, *b, *c]), "{a:x} {b:x} {c:x}");
            }
        }
    }

    proptest! {
        /// 一度丸めとするのは、確かめる module が 1 を返したときだけ。
        #[test]
        fn only_an_answer_of_one_is_fused(answer in prop_oneof![Just(0), Just(1), Just(-1), any::<i32>()]) {
            prop_assert_eq!(MultiplyAdd::answered(answer) == MultiplyAdd::Once, answer == 1);
        }
    }
}

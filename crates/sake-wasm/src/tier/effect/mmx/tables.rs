//! MMX の演算に当たる SIMD の命令の表。

use sake_cpu::inst::sse::{Int, Lane, Mix};
use wasm_encoder::Instruction;

/// 二つの v128 (一つ目、二つ目の順に積んである) から一つの v128 を作る命令の列。無ければ、その幅の命令は x86 に無い。
pub(in crate::tier::effect) type Pair = Option<&'static [Instruction<'static>]>;

/// 16 ビットの欄の積の上位を下の 64 ビットへ集める並べ替え (4 つの 32 ビットの積の上の 16 ビット)。
pub(super) const HIGH_WORDS: Instruction<'static> = Instruction::I8x16Shuffle([2, 3, 6, 7, 10, 11, 14, 15, 2, 3, 6, 7, 10, 11, 14, 15]);

/// 二つの v128 の下の 64 ビットを並べる (飽和して詰める命令の前)。
pub(super) const JOIN: Instruction<'static> = Instruction::I8x16Shuffle([0, 1, 2, 3, 4, 5, 6, 7, 16, 17, 18, 19, 20, 21, 22, 23]);

/// 欄ごとの整数の演算 `op` (欄の幅 `lane`) の命令の列。
///
/// # 契約
/// - 拒む: x86 の MMX に無い幅の組なら `None`
/// - 後: 下の 64 ビットの各欄が参照実行器の lanes::int と同じ値になる命令の列 @test(every_mmx_instruction_is_computed_in_the_optimizing_tier)
pub(in crate::tier::effect) const fn int(op: Int, lane: Lane) -> Pair {
    use Instruction as I;
    Some(match (op, lane) {
        (Int::Add, Lane::B) => &[I::I8x16Add],
        (Int::Add, Lane::W) => &[I::I16x8Add],
        (Int::Add, Lane::D) => &[I::I32x4Add],
        (Int::Add, Lane::Q) => &[I::I64x2Add],
        (Int::Sub, Lane::B) => &[I::I8x16Sub],
        (Int::Sub, Lane::W) => &[I::I16x8Sub],
        (Int::Sub, Lane::D) => &[I::I32x4Sub],
        (Int::Sub, Lane::Q) => &[I::I64x2Sub],
        (Int::AddSigned, Lane::B) => &[I::I8x16AddSatS],
        (Int::AddSigned, Lane::W) => &[I::I16x8AddSatS],
        (Int::AddUnsigned, Lane::B) => &[I::I8x16AddSatU],
        (Int::AddUnsigned, Lane::W) => &[I::I16x8AddSatU],
        (Int::SubSigned, Lane::B) => &[I::I8x16SubSatS],
        (Int::SubSigned, Lane::W) => &[I::I16x8SubSatS],
        (Int::SubUnsigned, Lane::B) => &[I::I8x16SubSatU],
        (Int::SubUnsigned, Lane::W) => &[I::I16x8SubSatU],
        (Int::Equal, Lane::B) => &[I::I8x16Eq],
        (Int::Equal, Lane::W) => &[I::I16x8Eq],
        (Int::Equal, Lane::D) => &[I::I32x4Eq],
        (Int::Greater, Lane::B) => &[I::I8x16GtS],
        (Int::Greater, Lane::W) => &[I::I16x8GtS],
        (Int::Greater, Lane::D) => &[I::I32x4GtS],
        (Int::MulLow, Lane::W) => &[I::I16x8Mul],
        (Int::MulHigh, Lane::W) => &[I::I32x4ExtMulLowI16x8S, I::V128Const(0), HIGH_WORDS],
        (Int::MulHighUnsigned, Lane::W) => &[I::I32x4ExtMulLowI16x8U, I::V128Const(0), HIGH_WORDS],
        (Int::Average, Lane::B) => &[I::I8x16AvgrU],
        (Int::Average, Lane::W) => &[I::I16x8AvgrU],
        (Int::MinUnsigned, Lane::B) => &[I::I8x16MinU],
        (Int::MaxUnsigned, Lane::B) => &[I::I8x16MaxU],
        (Int::MinSigned, Lane::W) => &[I::I16x8MinS],
        (Int::MaxSigned, Lane::W) => &[I::I16x8MaxS],
        (Int::AddSigned | Int::AddUnsigned | Int::SubSigned | Int::SubUnsigned | Int::Average, Lane::D | Lane::Q)
        | (Int::Equal | Int::Greater, Lane::Q)
        | (Int::MulLow | Int::MulHigh | Int::MulHighUnsigned | Int::MinSigned | Int::MaxSigned, Lane::B | Lane::D | Lane::Q)
        | (Int::MinUnsigned | Int::MaxUnsigned, Lane::W | Lane::D | Lane::Q) => return None,
    })
}

/// 並べ替える・混ぜる・詰める演算 `op` の命令の列。
///
/// # 契約
/// - 拒む: x86 の MMX に無い幅の組なら `None`
/// - 後: 下の 64 ビットが参照実行器の lanes::mix (64 ビットの幅) と同じ値になる命令の列 @test(every_mmx_instruction_is_computed_in_the_optimizing_tier)
pub(super) const fn mix(op: Mix) -> Pair {
    use Instruction as I;
    Some(match op {
        Mix::UnpackLow(Lane::B) => &[I::I8x16Shuffle([0, 16, 1, 17, 2, 18, 3, 19, 0, 16, 1, 17, 2, 18, 3, 19])],
        Mix::UnpackLow(Lane::W) => &[I::I8x16Shuffle([0, 1, 16, 17, 2, 3, 18, 19, 0, 1, 16, 17, 2, 3, 18, 19])],
        Mix::UnpackLow(Lane::D) => &[I::I8x16Shuffle([0, 1, 2, 3, 16, 17, 18, 19, 0, 1, 2, 3, 16, 17, 18, 19])],
        Mix::UnpackHigh(Lane::B) => &[I::I8x16Shuffle([4, 20, 5, 21, 6, 22, 7, 23, 4, 20, 5, 21, 6, 22, 7, 23])],
        Mix::UnpackHigh(Lane::W) => &[I::I8x16Shuffle([4, 5, 20, 21, 6, 7, 22, 23, 4, 5, 20, 21, 6, 7, 22, 23])],
        Mix::UnpackHigh(Lane::D) => &[I::I8x16Shuffle([4, 5, 6, 7, 20, 21, 22, 23, 4, 5, 6, 7, 20, 21, 22, 23])],
        Mix::PackSigned(Lane::W) => &[JOIN, I::V128Const(0), I::I8x16NarrowI16x8S],
        Mix::PackSigned(Lane::D) => &[JOIN, I::V128Const(0), I::I16x8NarrowI32x4S],
        Mix::PackUnsigned => &[JOIN, I::V128Const(0), I::I8x16NarrowI16x8U],
        Mix::MulWide => &[I::I64x2ExtMulLowI32x4U],
        Mix::MulAdd => &[I::I32x4DotI16x8S],
        Mix::UnpackLow(Lane::Q) | Mix::UnpackHigh(Lane::Q) | Mix::PackSigned(Lane::B | Lane::Q) | Mix::SumAbsDiff => return None,
    })
}

/// PSHUFW の即値 `order` の並べ替え (一つの v128 を二つの引数にして使う)。
///
/// # 契約
/// - 後: 下の 64 ビットの 16 ビットの欄 i が、元の欄 (order >> 2i) & 3 になるバイトの並び @test(every_mmx_instruction_is_computed_in_the_optimizing_tier)
pub(super) fn words(order: u8) -> [u8; 16] {
    let mut bytes = [0u8; 16];
    for (at, pair) in (0u32..).zip(bytes.as_chunks_mut::<2>().0) {
        let from = order.unbounded_shr(at.wrapping_rem(4).wrapping_mul(2)) & 3;
        *pair = [from << 1, from << 1 | 1];
    }
    bytes
}

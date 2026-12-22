//! 128 ビットの値の欄ごとの命令のうち、32 ビットの最適化の段 ([`crate::tier`]) と 64 ビットのブロック ([`crate::wide`]) で同じもの。

use sake_cpu::inst::sse::{Lane, Shift};
use wasm_encoder::Instruction;

/// 欄ごとのシフト `op` (欄の幅 `lane`、量は i32) の命令。
///
/// # 契約
/// - 後: 量が欄の幅より小さければ、各欄が参照実行器の lanes::shift と同じ値になる命令 @test(every_mmx_instruction_is_computed_in_the_optimizing_tier) @test(every_vector_operation_runs_the_same_in_wasm)
pub(crate) const fn shift(op: Shift, lane: Lane) -> Instruction<'static> {
    match (op, lane) {
        (Shift::Left, Lane::B) => Instruction::I8x16Shl,
        (Shift::Left, Lane::W) => Instruction::I16x8Shl,
        (Shift::Left, Lane::D) => Instruction::I32x4Shl,
        (Shift::Left, Lane::Q) => Instruction::I64x2Shl,
        (Shift::Right, Lane::B) => Instruction::I8x16ShrU,
        (Shift::Right, Lane::W) => Instruction::I16x8ShrU,
        (Shift::Right, Lane::D) => Instruction::I32x4ShrU,
        (Shift::Right, Lane::Q) => Instruction::I64x2ShrU,
        (Shift::Arithmetic, Lane::B) => Instruction::I8x16ShrS,
        (Shift::Arithmetic, Lane::W) => Instruction::I16x8ShrS,
        (Shift::Arithmetic, Lane::D) => Instruction::I32x4ShrS,
        (Shift::Arithmetic, Lane::Q) => Instruction::I64x2ShrS,
    }
}

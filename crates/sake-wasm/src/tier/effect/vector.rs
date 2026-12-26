//! 最適化の段の SSE2 の 128 ビットの整数の演算・変換・シフト: v128 の写し ([`super::packed`]) の上で計算する。
//!
//! 整数の演算とシフトは例外を起こさず MXCSR を読まないので、必ず計算する。変換は、例外のフラグを変えうる入力なら
//! 命令の前の状態で参照実行器へ抜ける ([`super::guard`])。

use sake_cpu::ieee::Size;
use sake_cpu::inst::sse::{Convert, Int, Lane, Mix, Shift};
use sake_num::{Absent, OrAbsent as _};
use sake_ssa::ir::{Node, Step, Value, Vector};
use wasm_encoder::Instruction;

use super::super::Tier;
use super::mmx::int;
use crate::lanes::shift;
use crate::abi::Code;

/// 幅 `lane` の欄を、二つの v128 の下半分 (`high` なら上半分) から交互に並べるバイトの並び。
///
/// # 契約
/// - 後: 結果の欄 2i が一つ目の、2i+1 が二つ目の、(上半分なら半分だけ先の) 欄 i になるバイトの並び @test(every_integer_instruction_stays_in_the_module)
///
/// 篩型で絞らない: 並びはビットの組み立てで、0 から 31 に収まることは篩型に載らない
fn interleaved(lane: Lane, high: bool) -> [u8; 16] {
    // 欄のバイト数の対数。
    let log = match lane {
        Lane::B => 0,
        Lane::W => 1,
        Lane::D => 2,
        Lane::Q => 3,
    };
    let within = (1u8 << log).wrapping_sub(1);
    let first = if high { 8 } else { 0 };
    let mut bytes = [0u8; 16];
    for (at, byte) in (0u8..).zip(bytes.iter_mut()) {
        let index = at >> log;
        // 元の欄の番号 index / 2 と欄の中のバイトの位置。奇数の欄は二つ目 (16 から先) から。
        *byte = ((index >> 1) << log | at & within) | first | (index & 1) << 4;
    }
    bytes
}

/// 二つの 32 ビットの積の並び (下と上) から、16 ビットの積の上位を集める並べ替え。
const HIGH_WORDS: Instruction<'static> = Instruction::I8x16Shuffle([2, 3, 6, 7, 10, 11, 14, 15, 18, 19, 22, 23, 26, 27, 30, 31]);
/// 32 ビットの欄 0 と 2 を下の 64 ビットへ集める並べ替え。
const EVEN_DWORDS: Instruction<'static> = Instruction::I8x16Shuffle([0, 1, 2, 3, 8, 9, 10, 11, 0, 1, 2, 3, 8, 9, 10, 11]);

impl Tier<'_> {
    /// 128 ビットの演算 `op` (作用 `k`、命令 `step` の中)。
    ///
    /// # 契約
    /// - 前: 値 `src` は計算してある (直に読むなら読み出しの作用は値を作らない) @caller
    /// - 後: 演算の結果を XMM `dst` の写しへ置く命令を足す。変換が例外のフラグを変えうる入力と、x86 に無い幅の組では、XMM も MXCSR も変えずに `before` で Interpret で抜ける @test(every_integer_instruction_stays_in_the_module) @test(conversions_run_the_same_as_the_reference_on_special_values) @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Vector, u8, [Value; 4], Option<Step>, u32) -> ())]
    pub(super) fn vector(&mut self, k: u32, op: Vector, dst: u8, src: [Value; 4], before: Option<Step>, step: u32) {
        use Instruction as I;
        let (b, _) = self.vector_source(k, src);
        if let Vector::Convert(kind) = op {
            return self.convert_lanes(kind, dst, b, before, step);
        }
        let a = self.vector_of(dst);
        let pair = |tier: &mut Self, sequence: &[I<'static>]| {
            tier.op(I::LocalGet(a));
            tier.op(I::LocalGet(b));
            for instruction in sequence {
                tier.op(instruction.clone());
            }
        };
        match op {
            Vector::Int(Int::MulHigh, Lane::W) => {
                pair(self, &[I::I32x4ExtMulLowI16x8S]);
                pair(self, &[I::I32x4ExtMulHighI16x8S, HIGH_WORDS]);
            }
            Vector::Int(Int::MulHighUnsigned, Lane::W) => {
                pair(self, &[I::I32x4ExtMulLowI16x8U]);
                pair(self, &[I::I32x4ExtMulHighI16x8U, HIGH_WORDS]);
            }
            Vector::Int(op, lane) => match int(op, lane) {
                Some(sequence) => pair(self, sequence),
                None => return self.exit(before, step, Code::Interpret),
            },
            Vector::Mix(Mix::UnpackLow(lane)) => pair(self, &[I::I8x16Shuffle(interleaved(lane, false))]),
            Vector::Mix(Mix::UnpackHigh(lane)) => pair(self, &[I::I8x16Shuffle(interleaved(lane, true))]),
            Vector::Mix(Mix::PackSigned(Lane::W)) => pair(self, &[I::I8x16NarrowI16x8S]),
            Vector::Mix(Mix::PackSigned(Lane::D)) => pair(self, &[I::I16x8NarrowI32x4S]),
            Vector::Mix(Mix::PackSigned(Lane::B | Lane::Q)) => return self.exit(before, step, Code::Interpret),
            Vector::Mix(Mix::PackUnsigned) => pair(self, &[I::I8x16NarrowI16x8U]),
            Vector::Mix(Mix::MulAdd) => pair(self, &[I::I32x4DotI16x8S]),
            Vector::Mix(Mix::MulWide) => {
                for local in [a, b] {
                    self.op(I::LocalGet(local));
                    self.op(I::LocalGet(local));
                    self.op(EVEN_DWORDS);
                }
                self.op(I::I64x2ExtMulLowI32x4U);
            }
            Vector::Mix(Mix::SumAbsDiff) => {
                pair(self, &[I::I8x16MaxU]);
                pair(self, &[I::I8x16MinU, I::I8x16Sub]);
                self.sum_bytes();
            }
            Vector::Convert(_) => {}
        }
        self.set_vector(dst, None);
    }

    /// 欄の並びの変換 `kind`: 局所変数 `b` を変換して XMM `dst` へ書く。
    ///
    /// # 契約
    /// - 前: `b` は二つ目のオペランドの局所変数 @caller
    /// - 後: 例外のフラグを変えうる入力 (丸めるものは MXCSR が既定でないときも) なら `before` で Interpret で抜け、でなければ変換した値を XMM `dst` の写しへ置く命令を足す @test(conversions_run_the_same_as_the_reference_on_special_values)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Convert, u8, u32, Option<Step>, u32) -> ())]
    fn convert_lanes(&mut self, kind: Convert, dst: u8, b: u32, before: Option<Step>, step: u32) {
        use Instruction as I;
        let r = self.vector_work(1);
        match kind {
            // 32 ビットの整数は倍精度で常に正確。
            Convert::IntsToDoubles => {
                self.op(I::LocalGet(b));
                self.op(I::F64x2ConvertLowI32x4S);
                self.set_vector(dst, Some(Size::Double));
            }
            Convert::IntsToSingles => {
                self.require_fast_mxcsr(before, step);
                self.op(I::LocalGet(b));
                self.op(I::F32x4ConvertI32x4S);
                self.set_vector(dst, Some(Size::Single));
            }
            Convert::Packed(from) => {
                if from == Size::Double {
                    self.require_fast_mxcsr(before, step);
                }
                self.op(I::LocalGet(b));
                self.op(match from {
                    Size::Single => I::F64x2PromoteLowF32x4,
                    Size::Double => I::F32x4DemoteF64x2Zero,
                });
                self.op(I::LocalSet(r));
                self.resized_guard(from, b, r, before, step);
                self.op(I::LocalGet(r));
                self.set_vector(dst, Some(from.other()));
            }
            Convert::SinglesToInts(truncate) => {
                self.require_fast_mxcsr(before, step);
                self.op(I::LocalGet(b));
                self.op(if truncate { I::F32x4Trunc } else { I::F32x4Nearest });
                self.op(I::LocalSet(r));
                self.int_range_guard(Size::Single, r, before, step);
                self.op(I::LocalGet(r));
                self.op(I::I32x4TruncSatF32x4S);
                self.set_vector(dst, None);
            }
            Convert::DoublesToInts(truncate) => {
                self.require_fast_mxcsr(before, step);
                self.op(I::LocalGet(b));
                self.op(if truncate { I::F64x2Trunc } else { I::F64x2Nearest });
                self.op(I::LocalSet(r));
                self.int_range_guard(Size::Double, r, before, step);
                self.op(I::LocalGet(r));
                self.op(I::I32x4TruncSatF64x2SZero);
                self.set_vector(dst, None);
            }
        }
    }

    /// PSLL・PSRL・PSRA: 64 ビットの量 `count` (定数か、作用 `k` の値か、直に読む半分) だけ XMM `dst` を欄ごとにずらす。
    /// 整数の演算なので MXCSR を見ず、必ず計算する。
    ///
    /// # 契約
    /// - 前: 値 `count` は計算してある (直に読むなら読み出しの作用は値を作らない) @caller
    /// - 後: 量が欄の幅以上なら論理は 0、算術は符号で埋め、でなければ欄ごとにずらした値を XMM `dst` の写しへ置く命令を足す @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier) @test(comparisons_and_shifts_by_a_register_stay_in_the_module)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, (Shift, Lane), u8, [Value; 2]) -> ())]
    pub(super) fn shift_by(&mut self, k: u32, (op, lane): (Shift, Lane), dst: u8, [low, high]: [Value; 2]) {
        let most = i64::from(lane.bits().saturating_sub(1));
        if let (Some(Node::Const(low)), Some(Node::Const(high))) = (self.block.node(low), self.block.node(high)) {
            return self.shift_const((op, lane), dst, u64::from(low) | (u64::from(high) << 32));
        }
        let source = self.direct(k);
        // 直に読めない量は、二度使うので作業用の f64 の局所変数にビットのまま置く。
        let kept = self.float_local(Size::Double, 1);
        if source.is_none() {
            self.operand_bits(Size::Double, low, high);
            self.op(Instruction::F64ReinterpretI64);
            self.op(Instruction::LocalSet(kept));
        }
        let count = |tier: &mut Self| {
            if let Some(source) = source {
                tier.half_bits(Size::Double, source);
            } else {
                tier.op(Instruction::LocalGet(kept));
                tier.op(Instruction::I64ReinterpretF64);
            }
        };
        let within = |tier: &mut Self| {
            count(tier);
            tier.op(Instruction::I64Const(most));
            tier.op(Instruction::I64LeU);
            tier.op(Instruction::Select);
        };
        let vector = self.vector_of(dst);
        self.op(Instruction::LocalGet(vector));
        count(self);
        match op {
            // 論理: 量が欄の幅以上なら 0 を選ぶ (Wasm は量を欄の幅で割った余りだけずらす)。
            Shift::Left | Shift::Right => {
                self.op(Instruction::I32WrapI64);
                self.op(shift(op, lane));
                self.op(Instruction::V128Const(0));
                within(self);
            }
            // 算術: 量を欄の幅の一つ手前までに抑える。
            Shift::Arithmetic => {
                self.op(Instruction::I64Const(most));
                within(self);
                self.op(Instruction::I32WrapI64);
                self.op(shift(op, lane));
            }
        }
        self.set_vector(dst, None);
    }

    /// PSLL・PSRL・PSRA の、量が定数 `count` の形。
    ///
    /// # 契約
    /// - 後: 量が欄の幅以上なら論理は 0、算術は符号で埋め、でなければ欄ごとにずらした値を XMM `dst` の写しへ置く命令を足す @test(comparisons_and_shifts_by_a_register_stay_in_the_module) @test(every_integer_instruction_stays_in_the_module)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 量は全ての値を受け付ける
    #[flux_rs::spec(fn(&mut Self, (Shift, Lane), u8, u64) -> ())]
    fn shift_const(&mut self, (op, lane): (Shift, Lane), dst: u8, count: u64) {
        let most = lane.bits().saturating_sub(1);
        match (op, u32::try_from(count).ok().filter(|count| *count <= most)) {
            (Shift::Left | Shift::Right, None) => self.op(Instruction::V128Const(0)),
            (_, count) => {
                let vector = self.vector_of(dst);
                self.op(Instruction::LocalGet(vector));
                self.konst(count.absent(Absent::Omitted, most));
                self.op(shift(op, lane));
            }
        }
        self.set_vector(dst, None);
    }
}

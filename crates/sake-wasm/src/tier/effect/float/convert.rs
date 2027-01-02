//! 整数との変換、幅の変換、比較。

use sake_isa::Fraction;
use sake_cpu::ieee::Size;
use sake_cpu::inst::sse::Predicate;
use sake_ssa::ir::{Arith, Step, Value};
use wasm_encoder::Instruction;
use crate::tier::Tier;
use crate::tier::effect::guard::{Operands, Shape};
use crate::tier::xmm::{ScalarFact, half};
use crate::abi::Code;
use super::{kind};

impl Tier<'_> {
    /// CVT(T)SS2SI・CVT(T)SD2SI・CVT(T)PS2PI の一つの欄: 変換した値を作用 `k` の値にする。MXCSR が既定でないか、範囲の外か
    /// NaN なら `before` で抜ける。
    #[flux_rs::spec(fn(&mut Self, u32, (Size, Fraction), [Value; 2], Option<Step>, u32) -> ())]
    pub(super) fn float_as_int(&mut self, k: u32, (size, fraction): (Size, Fraction), [low, high]: [Value; 2], before: Option<Step>, step: u32) {
        self.require_fast_mxcsr(before, step);
        let r = self.float_local(Size::Double, 2);
        match self.direct(k) {
            Some(source) => self.half_bits(size, source),
            None => self.operand_bits(size, low, high),
        }
        self.op(kind(size).from_bits);
        if size == Size::Single {
            self.op(Instruction::F64PromoteF32);
        }
        self.op(if fraction == Fraction::Cut { Instruction::F64Trunc } else { Instruction::F64Nearest });
        self.op(Instruction::LocalSet(r));
        // 範囲の外と NaN (比べると偽) は IE。
        self.op(Instruction::LocalGet(r));
        self.op(Instruction::F64Const((-2_147_483_648.0f64).into()));
        self.op(Instruction::F64Ge);
        self.op(Instruction::LocalGet(r));
        self.op(Instruction::F64Const(2_147_483_647.0f64.into()));
        self.op(Instruction::F64Le);
        self.op(Instruction::I32And);
        self.op(Instruction::I32Eqz);
        self.exit_if(before, step, Code::Interpret);
        self.op(Instruction::LocalGet(r));
        self.op(Instruction::I32TruncF64S);
        self.yielded(k);
    }

    /// CVTSS2SD・CVTSD2SS: 大きさ `from` の値をもう一方の大きさにして XMM `dst` の最下位の欄へ書く。広げる変換は正確なので、
    /// MXCSR を見るのは狭める変換だけ。
    ///
    /// # 契約
    /// - 前: 値 `src` は計算してある @caller
    /// - 後: 例外のフラグを変えうる入力なら `before` で Interpret で抜け、でなければ変換した値を XMM の下位の半分へ置く命令を足し (単精度は上位の欄を残す)、番人を通る値と記す @test(conversions_run_the_same_as_the_reference_on_special_values)
    #[flux_rs::spec(fn(&mut Self, u32, Size, sake_cpu::RegBits, [Value; 2], Option<Step>, u32) -> ())]
    pub(super) fn resize(&mut self, k: u32, from: Size, dst: sake_cpu::RegBits, src: [Value; 2], before: Option<Step>, step: u32) {
        let to = from.other();
        if from == Size::Double {
            self.require_fast_mxcsr(before, step);
        }
        let Operands { b, .. } = self.scalar_operands(k, from, None, src);
        let r = self.float_local(to, 2);
        self.op(Instruction::LocalGet(b));
        self.op(match from {
            Size::Single => Instruction::F64PromoteF32,
            Size::Double => Instruction::F32DemoteF64,
        });
        self.op(Instruction::LocalSet(r));
        self.resized_low_guard(from, b, r, before, step);
        self.op(Instruction::LocalGet(r));
        self.op(kind(to).to_bits);
        self.set_low(to, Some(ScalarFact { size: to, from_i32: false }), half(dst, 0));
    }

    /// COMISS・COMISD・UCOMISS・UCOMISD: XMM `a` の最下位の欄を二つ目と比べ、STATUS のビットを作用 `k` の値にする。入力が
    /// NaN でも非正規化数でもなければ例外は起きないので、MXCSR は見ない。
    ///
    /// # 契約
    /// - 前: 値 `src` は計算してある @caller
    /// - 後: 入力が NaN か非正規化数なら `before` で Interpret で抜け、でなければ小さければ CF、等しければ ZF、大きければ 0 を作用 `k` の値にする命令を足す @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier) @test(comparisons_and_shifts_by_a_register_stay_in_the_module)
    #[flux_rs::spec(fn(&mut Self, u32, Size, sake_cpu::RegBits, [Value; 2], Option<Step>, u32) -> ())]
    pub(super) fn compare_flags(&mut self, k: u32, size: Size, a: sake_cpu::RegBits, src: [Value; 2], before: Option<Step>, step: u32) {
        let operands = self.scalar_operands(k, size, Some(a), src);
        self.guard(Shape::Scalar(size), Arith::Compare(Predicate::Less), operands, before, step);
        // CF は最下位のビットなので、小さいかの真偽 (0 か 1) をそのまま使う。ZF は等しいかの真偽を上げる。
        const { assert!(sake_cpu::Flags::CF == 1, "CF は最下位のビット") };
        let (less, equal) = match size {
            Size::Single => (Instruction::F32Lt, Instruction::F32Eq),
            Size::Double => (Instruction::F64Lt, Instruction::F64Eq),
        };
        self.op(Instruction::LocalGet(operands.a));
        self.op(Instruction::LocalGet(operands.b));
        self.op(less);
        self.op(Instruction::LocalGet(operands.a));
        self.op(Instruction::LocalGet(operands.b));
        self.op(equal);
        self.konst(sake_cpu::Flags::ZF.trailing_zeros());
        self.op(Instruction::I32Shl);
        self.op(Instruction::I32Or);
        self.yielded(k);
    }

    /// CVTSI2SS・CVTSI2SD: 整数 `value` を変換して XMM `dst` の最下位の欄にする。単精度は不正確なら PE なので MXCSR が
    /// 既定でなければ命令の前の状態 `before` で抜ける。整数から作った値は 0 か正規化数。
    #[flux_rs::spec(fn(&mut Self, Size, u8, Value, Option<Step>, u32) -> ())]
    pub(super) fn convert_int(&mut self, size: Size, dst: u8, value: Value, before: Option<Step>, step: u32) {
        match size {
            // 不正確なら PE。
            Size::Single => self.require_fast_mxcsr(before, step),
            // 32 ビットの整数は倍精度で常に正確 (フラグを変えない)。
            Size::Double => {}
        }
        self.value(value);
        self.op(match size {
            Size::Single => Instruction::F32ConvertI32S,
            Size::Double => Instruction::F64ConvertI32S,
        });
        self.op(kind(size).to_bits);
        self.set_low(size, Some(ScalarFact { size, from_i32: true }), half(dst, 0));
    }

    /// CVTDQ2PD: 整数 `values` (下位から) を変換して XMM `dst` の二つの半分にする。倍精度で常に正確なので MXCSR は見ない。
    ///
    /// # 契約
    /// - 前: 値 `values` は計算してある @caller
    /// - 後: 半分ごとに変換した値を局所変数へ置く命令を足し、i32 由来の倍精度と記す @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    #[flux_rs::spec(fn(&mut Self, u8, [Value; 2]) -> ())]
    pub(super) fn convert_ints(&mut self, dst: u8, values: [Value; 2]) {
        for (value, lane) in values.into_iter().zip([0u8, 2]) {
            self.value(value);
            self.op(Instruction::F64ConvertI32S);
            self.op(Instruction::I64ReinterpretF64);
            self.set_low(Size::Double, Some(ScalarFact { size: Size::Double, from_i32: true }), half(dst, lane));
        }
    }
}

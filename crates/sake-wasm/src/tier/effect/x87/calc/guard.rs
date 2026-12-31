//! 丸めが二度になる値の見張り。

use sake_cpu::ieee::Size;
use sake_ssa::ir::Step;
use wasm_encoder::Instruction;
use crate::tier::effect::x87::{ABOVE_MIN, BELOW_SINGLE, HALF_SINGLE, INFINITY, MAGNITUDE, ZeroFrom};
use crate::abi::Code;
use crate::tier::Tier;
use crate::tier::x87::Form;

impl Tier<'_> {
    /// `operands` を f64 で計算した結果 `r` を、ブロックの精度の結果にする: 単精度なら 24 ビットへ丸め直す。最小の正規化数より
    /// 大きい有限の値か、`zero` の規則で正確な 0 でなければ `before` で抜ける。
    ///
    /// 53 ビットへ丸めてから 24 ビットへ丸めた値が、一度に 24 ビットへ丸めた値と違いうるのは、53 ビットへ丸めた値がちょうど
    /// 単精度の二つの値の真ん中になるときだけ。どの値も 24 ビットなら、53 ≥ 2 × 24 + 2 なので違わない (真ん中なら正確)。
    ///
    /// # 契約
    /// - 後: 条件が成り立たないか、単精度で `r` が二つの値の真ん中なのに単精度で表せない `operands` があれば、`before` で Interpret で抜け、単精度なら r を丸めた値にする命令を足す @test(single_precision_results_round_once_like_the_reference)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32], ZeroFrom, Option<Step>, u32) -> ())]
    pub(super) fn x87_guard(&mut self, r: u32, operands: &[u32], zero: ZeroFrom, before: Option<Step>, step: u32) {
        let word = self.x87.locals.tmp[1];
        let single = self.x87.plan.form == Form::Native(Size::Single);
        if single {
            self.x87_twice_rounded(r, operands, before, step);
            self.op(Instruction::LocalGet(r));
            self.x87_single_above_min(word);
        } else {
            self.op(Instruction::LocalGet(r));
            self.op(Instruction::I64ReinterpretF64);
            self.op(Instruction::I64Const(MAGNITUDE));
            self.op(Instruction::I64And);
            self.op(Instruction::I64Const(ABOVE_MIN));
            self.op(Instruction::I64Sub);
            self.op(Instruction::I64Const(INFINITY - ABOVE_MIN));
            self.op(Instruction::I64LtU);
        }
        self.x87_is_zero(r);
        match zero {
            ZeroFrom::Any => {}
            ZeroFrom::Either(a, b) => {
                self.x87_is_zero(a);
                // 両方が同じ値 (ST(0) どうしの二乗など) なら、片方の確かめで十分。
                if a != b {
                    self.x87_is_zero(b);
                    self.op(Instruction::I32Or);
                }
                self.op(Instruction::I32And);
            }
            ZeroFrom::First(a) => {
                self.x87_is_zero(a);
                self.op(Instruction::I32And);
            }
        }
        self.op(Instruction::I32Or);
        self.op(Instruction::I32Eqz);
        self.exit_if(before, step, Code::Interpret);
        if single {
            self.op(Instruction::LocalGet(word));
            self.op(Instruction::F32ReinterpretI32);
            self.op(Instruction::F64PromoteF32);
            self.op(Instruction::LocalSet(r));
            self.x87.singles.push(r);
        }
    }

    /// 53 ビットへ丸めた結果 `r` が単精度の二つの値の真ん中で、`operands` に単精度で表せない値があれば抜ける
    /// (表せると翻訳のときに分かっている値は見ない)。
    ///
    /// # 契約
    /// - 後: どの値も表せると分かっていれば何も足さない。他は条件が成り立てば `before` で Interpret で抜ける命令を足す @test(single_precision_results_round_once_like_the_reference)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32], Option<Step>, u32) -> ())]
    pub(super) fn x87_twice_rounded(&mut self, r: u32, operands: &[u32], before: Option<Step>, step: u32) {
        let mut unknown = operands.iter().copied().filter(|operand| !self.x87.singles.contains(operand)).collect::<Vec<u32>>().into_iter();
        let Some(first) = unknown.next() else { return };
        self.op(Instruction::LocalGet(first));
        self.op(Instruction::I64ReinterpretF64);
        for operand in unknown {
            self.op(Instruction::LocalGet(operand));
            self.op(Instruction::I64ReinterpretF64);
            self.op(Instruction::I64Or);
        }
        self.op(Instruction::I64Const(BELOW_SINGLE));
        self.op(Instruction::I64And);
        self.op(Instruction::I64Const(0));
        self.op(Instruction::I64Ne);
        self.op(Instruction::LocalGet(r));
        self.op(Instruction::I64ReinterpretF64);
        self.op(Instruction::I64Const(BELOW_SINGLE));
        self.op(Instruction::I64And);
        self.op(Instruction::I64Const(HALF_SINGLE));
        self.op(Instruction::I64Eq);
        self.op(Instruction::I32And);
        self.exit_if(before, step, Code::Interpret);
    }
}

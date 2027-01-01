//! 最適化の段の x87 の計算の部品: メモリの相手の変換、四則と一つの相手の演算と番人、比べる命令、FCMOVcc の条件、
//! FNSTSW の値、FLDCW。

use sake_cpu::f80::Integer;
use sake_cpu::fpu::{Calc, LazyC1};
use sake_cpu::inst::x87::{Arith, Operand, Real, Unary, X87};
use sake_ssa::ir::{Effect, Step, Unit, Value, X87Step};
use sake_num::Clamped;
use wasm_encoder::Instruction;

use super::{C1, DOUBLE_EXPONENT, DOUBLE_NORMALS, EXACT_BIAS, EXACT_SPAN, MAGNITUDE, Mode, SINGLE_EXPONENT, SINGLE_NORMALS, Second, Track, ZeroFrom, ordered};
use crate::abi::Code;
use crate::tier::Tier;
use crate::tier::x87::Form;

mod guard;
mod control;

impl Tier<'_> {
    /// 作用 `k` が m64 を読み、次の x87 の命令が値をそのまま m64 へ書いて下ろすか。
    ///
    /// # 契約
    /// - 後: `k` が FLD m64 で、後の初めの x87 の作用が FSTP m64 なら真 @test(denormal_copies_stay_in_the_module)
    pub(in crate::tier) fn x87_copied(&self, k: u32) -> bool {
        let at = usize::clamped(k);
        let op = |effect: &Effect| if let Effect::X87(X87Step { op: Unit::X87(lifted), .. }) = effect { Some(lifted.get()) } else { None };
        let mut rest = self.block.effects.iter().skip(at);
        matches!(rest.next().and_then(op), Some(X87::Load(Operand::Real(_, Real::F64))))
            && matches!(rest.find_map(op), Some(X87::Store { dst: Operand::Real(_, Real::F64), pop: true, .. }))
    }

    /// 写すだけの値は、非正規化数でも、DE がもう立っていて隠されていれば通す (状態語もビットも変わらない)。
    /// 積んである番人の答えに、この条件を足す。
    fn x87_copied_denormal(&mut self, wide: u32) {
        let l = self.x87.locals;
        self.op(Instruction::LocalGet(wide));
        self.op(Instruction::I64Const(DOUBLE_EXPONENT));
        self.op(Instruction::I64And);
        self.op(Instruction::I64Eqz);
        self.op(Instruction::LocalGet(l.sw));
        self.op(Instruction::LocalGet(l.cw));
        self.op(Instruction::I32And);
        self.konst(1);
        self.op(Instruction::I32ShrU);
        self.konst(1);
        self.op(Instruction::I32And);
        self.op(Instruction::I32And);
        self.op(Instruction::I32Or);
    }

    /// メモリの相手 `operand` の読んだ値 `src` (32 ビットの欄、下位から) を新しい f64 の局所変数にする。
    ///
    /// # 契約
    /// - 後: 浮動小数点数は 0 か正規化数でなければ `before` で Interpret で抜け、64 ビットの整数は ±2^53 の外なら抜け、値を新しい局所変数へ置いてその局所変数を返す命令を足す @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    #[flux_rs::spec(fn(&mut Self, Operand, [Value; 3], Option<Step>, u32) -> u32)]
    pub(super) fn x87_memory(&mut self, operand: Operand, src: [Value; 3], before: Option<Step>, step: u32) -> u32 {
        if self.x87.plan.form.extended() {
            return self.x87_extended_memory(operand, src, before, step);
        }
        let l = self.x87.locals;
        let (word, wide) = (l.tmp[1], l.wide[0]);
        let value = self.x87_fresh();
        let [low, high, _] = src;
        let quad = |tier: &mut Self| {
            tier.value(low);
            tier.op(Instruction::I64ExtendI32U);
            tier.value(high);
            tier.op(Instruction::I64ExtendI32U);
            tier.op(Instruction::I64Const(32));
            tier.op(Instruction::I64Shl);
            tier.op(Instruction::I64Or);
            tier.op(Instruction::LocalTee(wide));
        };
        match operand {
            Operand::Real(_, Real::F32) => {
                // 指数が 0 でも全て 1 でもないか、符号を除いて 0。
                self.value(low);
                self.op(Instruction::LocalTee(word));
                self.konst(SINGLE_EXPONENT);
                self.op(Instruction::I32And);
                self.konst(0x0080_0000);
                self.op(Instruction::I32Sub);
                self.konst(SINGLE_NORMALS);
                self.op(Instruction::I32LtU);
                self.op(Instruction::LocalGet(word));
                self.konst(0x7FFF_FFFF);
                self.op(Instruction::I32And);
                self.op(Instruction::I32Eqz);
                self.op(Instruction::I32Or);
                self.op(Instruction::I32Eqz);
                self.exit_if(before, step, Code::Interpret);
                self.op(Instruction::LocalGet(word));
                self.op(Instruction::F32ReinterpretI32);
                self.op(Instruction::F64PromoteF32);
            }
            Operand::Real(_, Real::F64) => {
                quad(self);
                self.op(Instruction::I64Const(DOUBLE_EXPONENT));
                self.op(Instruction::I64And);
                self.op(Instruction::I64Const(1 << 52));
                self.op(Instruction::I64Sub);
                self.op(Instruction::I64Const(DOUBLE_NORMALS));
                self.op(Instruction::I64LtU);
                self.op(Instruction::LocalGet(wide));
                self.op(Instruction::I64Const(MAGNITUDE));
                self.op(Instruction::I64And);
                self.op(Instruction::I64Eqz);
                self.op(Instruction::I32Or);
                if self.x87.copied {
                    self.x87_copied_denormal(wide);
                }
                self.op(Instruction::I32Eqz);
                self.exit_if(before, step, Code::Interpret);
                self.op(Instruction::LocalGet(wide));
                self.op(Instruction::F64ReinterpretI64);
            }
            Operand::Int(_, Integer::I16) => {
                self.value(low);
                self.konst(16);
                self.op(Instruction::I32Shl);
                self.konst(16);
                self.op(Instruction::I32ShrS);
                self.op(Instruction::F64ConvertI32S);
            }
            Operand::Int(_, Integer::I32) => {
                self.value(low);
                self.op(Instruction::F64ConvertI32S);
            }
            Operand::Int(_, Integer::I64) => {
                quad(self);
                self.op(Instruction::I64Const(EXACT_BIAS));
                self.op(Instruction::I64Add);
                self.op(Instruction::I64Const(EXACT_SPAN));
                self.op(Instruction::I64GtU);
                self.exit_if(before, step, Code::Interpret);
                self.op(Instruction::LocalGet(wide));
                self.op(Instruction::F64ConvertI64S);
            }
            // 倍精度の形で訳さない m80 と、持ち上げない形 (BCD) と ST(i) は来ない (handled)。来れば命令の前で抜ける。
            Operand::Real(_, Real::F80) | Operand::Bcd(_) | Operand::St(_) => {
                self.exit(before, step, Code::Interpret);
                self.op(Instruction::F64Const(0.0.into()));
            }
        }
        self.op(Instruction::LocalSet(value));
        if matches!(operand, Operand::Real(_, Real::F32) | Operand::Int(_, Integer::I16)) {
            self.x87.singles.push(value);
        }
        value
    }

    /// 積んである f64 を単精度へ丸めて、ビットを i32 の局所変数 `word` へ置き、最小の正規化数より大きい有限の値かを積む。
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    pub(super) fn x87_single_above_min(&mut self, word: u32) {
        self.op(Instruction::F32DemoteF64);
        self.op(Instruction::I32ReinterpretF32);
        self.op(Instruction::LocalTee(word));
        self.konst(0x7FFF_FFFF);
        self.op(Instruction::I32And);
        self.konst(0x0080_0001);
        self.op(Instruction::I32Sub);
        self.konst(SINGLE_EXPONENT - 0x0080_0001);
        self.op(Instruction::I32LtU);
    }

    /// f64 の局所変数 `local` が 0 (+0 か -0) かを積む。
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    pub(super) fn x87_is_zero(&mut self, local: u32) {
        self.op(Instruction::LocalGet(local));
        self.op(Instruction::F64Const(0.0.into()));
        self.op(Instruction::F64Eq);
    }

    /// 四則 `op` を `a` (ST(0) か行き先) と `b` に施した結果の新しい局所変数。C1 を `next` に入れる。
    ///
    /// # 契約
    /// - 後: arith_ok を確かめ、f64 で計算し、番人 (足し算・引き算は 0 なら正確、掛け算はどちらかが 0、割り算は割られる数が 0 のときだけ 0 が正確) が外れれば抜ける命令を足す。C1 は遅延した演算 @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    #[flux_rs::spec(fn(&mut Self, Arith, u32, u32, &mut Track, Option<Step>, u32) -> u32)]
    pub(super) fn x87_arith(&mut self, op: Arith, a: u32, b: u32, next: &mut Track, before: Option<Step>, step: u32) -> u32 {
        let Form::Native(size) = self.x87.plan.form else {
            Self::x87_known_c1(next);
            return self.x87_extended_arith(op, a, b, before, step);
        };
        self.x87_mode(Mode::Arith, before, step);
        let (calc, first, second) = ordered(op, a, b);
        let value = self.x87_fresh();
        self.op(Instruction::LocalGet(first));
        self.op(Instruction::LocalGet(second));
        let (instruction, zero) = match calc {
            Calc::Add => (Instruction::F64Add, ZeroFrom::Any),
            Calc::Sub => (Instruction::F64Sub, ZeroFrom::Any),
            Calc::Mul => (Instruction::F64Mul, ZeroFrom::Either(first, second)),
            Calc::Div => (Instruction::F64Div, ZeroFrom::First(first)),
            Calc::Sqrt => return self.x87_unary(Unary::Sqrt, first, next, before, step),
        };
        self.op(instruction);
        self.op(Instruction::LocalSet(value));
        self.x87_guard(value, &[first, second], zero, before, step);
        next.c1 = C1::Lazy { op: LazyC1::Calc(calc, size), a: first, b: Second::Value(second) };
        value
    }

    /// 一つの相手の演算 `unary` を `a` (ST(0)) に施した結果の新しい局所変数。C1 を `next` に入れる。
    ///
    /// # 契約
    /// - 後: FCHS・FABS は符号を変え (C1 = 0)、FSQRT は arith_ok を確かめて番人 (0 は正確) で、FRNDINT は pe を確かめて RC で丸める (C1 は遅延) 命令を足す @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    #[flux_rs::spec(fn(&mut Self, Unary, u32, &mut Track, Option<Step>, u32) -> u32)]
    pub(super) fn x87_unary(&mut self, unary: Unary, a: u32, next: &mut Track, before: Option<Step>, step: u32) -> u32 {
        let Form::Native(size) = self.x87.plan.form else {
            if matches!(unary, Unary::Sqrt | Unary::Round) {
                Self::x87_known_c1(next);
            }
            return self.x87_extended_unary(unary, a, before, step);
        };
        let value = self.x87_fresh();
        match unary {
            Unary::Negate | Unary::Abs => {
                self.op(Instruction::LocalGet(a));
                self.op(if unary == Unary::Negate { Instruction::F64Neg } else { Instruction::F64Abs });
                self.op(Instruction::LocalSet(value));
                if self.x87.singles.contains(&a) {
                    self.x87.singles.push(value);
                }
            }
            Unary::Sqrt => {
                self.x87_mode(Mode::Arith, before, step);
                self.op(Instruction::LocalGet(a));
                self.op(Instruction::F64Sqrt);
                self.op(Instruction::LocalSet(value));
                self.x87_guard(value, &[a], ZeroFrom::Any, before, step);
                next.c1 = C1::Lazy { op: LazyC1::Calc(Calc::Sqrt, size), a, b: Second::Fixed(0) };
            }
            Unary::Round => {
                self.x87_mode(Mode::Precise, before, step);
                let rc = Second::Rc(self.x87_rc());
                self.x87_rounded(a, rc, value);
                next.c1 = C1::Lazy { op: LazyC1::Round, a, b: rc };
            }
        }
        value
    }

    /// `a` と `b` (`None` なら 0) を比べる (`compare` は f64.eq か f64.lt)。
    #[flux_rs::spec(fn(&mut Self, u32, Option<u32>, Instruction) -> ())]
    pub(super) fn x87_compare(&mut self, a: u32, b: Option<u32>, compare: Instruction<'static>) {
        self.op(Instruction::LocalGet(a));
        match b {
            Some(b) => self.op(Instruction::LocalGet(b)),
            None => self.op(Instruction::F64Const(0.0.into())),
        }
        self.op(compare);
    }
}

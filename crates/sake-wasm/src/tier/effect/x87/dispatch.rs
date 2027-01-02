//! x87 の命令を一つ書き出す。

use sake_cpu::f80::{Function, Math};
use sake_cpu::fpu::{C1 as C1_BIT, C2, CONDITIONS, EXCEPTIONS, STACK_FAULT};
use sake_cpu::inst::x87::{Constant, Operand, StatusTo, X87};
use sake_isa::QuietNan;
use sake_ssa::ir::{Lifted, Step, X87Step};
use wasm_encoder::Instruction;
use crate::tier::x87::{C1, Needs, Track};
use crate::tier::Tier;
use super::extended::Argument;
use crate::abi::Code;
use crate::float::{Op, STATUS, STATUS_SHIFT};
use super::{Bytes, CONDITION};

impl Tier<'_> {
    /// x87 の命令 `lifted` (作用 `k`、計算 `x`)。
    ///
    /// # 契約
    /// - 前: 読む値 (x.src) と書く番地は計算してある @caller
    /// - 後: 速い経路の条件が成り立てば f64 で計算して翻訳の途中の状態を命令の後にし (メモリへ書く命令は書き、FCOMI の形と FNSTSW AX は値を作用の値にする)、成り立たなければ `before` で Interpret で抜ける。スタックの誤りなら必ず抜け、後の x87 の命令を作らない @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    #[flux_rs::spec(fn(&mut Self, u32, Lifted, X87Step, Option<Step>, u32, Step) -> ())]
    pub(in crate::tier) fn x87(&mut self, k: u32, lifted: Lifted, x: X87Step, before: Option<Step>, step: u32, after: Step) {
        if self.x87.track.dead {
            return;
        }
        self.x87_enter(before, step);
        let op = lifted.get();
        if lifted.wide() && !self.x87.plan.form.extended() {
            self.exit(before, step, Code::Interpret);
            self.x87.track.dead = true;
            return;
        }
        let old = self.x87.track;
        let mut next = old;
        let moves = lifted.moves();
        if !next.apply(moves, false, &mut Needs::default()) {
            self.exit(before, step, Code::Interpret);
            self.x87.track.dead = true;
            return;
        }
        if !op.control() {
            next.ip = Some(x.at);
        }
        match crate::tier::x87::sets_c1(op) {
            crate::tier::x87::SetsC1::Zero => next.c1 = C1::Zero,
            crate::tier::x87::SetsC1::Kept | crate::tier::x87::SetsC1::Rounded => {}
        }
        // 書いた値: 積んだ後の TOP からの ST(i)。
        let pushed = |i: u8| usize::from(old.off.wrapping_add(if moves.push { 7 } else { 0 }).wrapping_add(i) & 7);
        let put = |next: &mut Track, i: u8, value: u32| {
            if let Some(slot) = next.value.get_mut(pushed(i)) {
                *slot = Some(value);
            }
        };
        match op {
            X87::Load(src) => {
                let value = self.x87_operand(&old, src, x.src, before, step);
                put(&mut next, 0, value);
            }
            X87::Constant(which) if self.x87.plan.form.extended() => {
                let value = self.x87_extended_constant(which);
                put(&mut next, 0, value);
            }
            X87::Constant(which) => {
                let value = self.x87_fresh();
                self.op(Instruction::F64Const(if which == Constant::One { 1.0 } else { 0.0 }.into()));
                self.op(Instruction::LocalSet(value));
                self.x87.singles.push(value);
                put(&mut next, 0, value);
            }
            X87::Store { dst, pop: _, fraction } => {
                let value = self.x87_st(&old, 0);
                match dst {
                    Operand::St(i) => put(&mut next, i, value),
                    Operand::Real(..) | Operand::Int(..) | Operand::Bcd(_) => {
                        let bytes = self.x87_stored(dst, fraction, value, &mut next, before, step);
                        // 80 ビットの値はそのまま書く (丸めないので、状態語へ入れる答えが無い)。
                        let computed = self.x87.plan.form.extended() && !matches!(bytes, Bytes::Ten(_));
                        self.unit_store(x.addr, bytes, before, step, after, |tier| {
                            if computed {
                                tier.x87_answered(C1_BIT);
                            }
                            tier.x87.track = next;
                        });
                        return;
                    }
                }
            }
            X87::StorePopQuiet(i) => {
                let value = self.x87_st(&old, 0);
                put(&mut next, i, value);
            }
            X87::ArithTo { op, dst, pop: _ } => {
                let (a, b) = (self.x87_st(&old, dst), self.x87_st(&old, 0));
                let value = self.x87_arith(op, a, b, &mut next, before, step);
                put(&mut next, dst, value);
            }
            X87::Arith { op, src } => {
                let a = self.x87_st(&old, 0);
                let b = self.x87_operand(&old, src, x.src, before, step);
                let value = self.x87_arith(op, a, b, &mut next, before, step);
                put(&mut next, 0, value);
            }
            X87::Compare { src, pops: _, quiet } => {
                let a = self.x87_st(&old, 0);
                let b = Some(self.x87_operand(&old, src, x.src, before, step));
                self.x87_condition(a, b, quiet, before, step);
            }
            X87::Test => {
                let a = self.x87_st(&old, 0);
                self.x87_condition(a, None, QuietNan::Raises, before, step);
            }
            X87::CompareFlags { src, pop: _, quiet } if self.x87.plan.form.extended() => {
                let (a, b) = (self.x87_st(&old, 0), self.x87_st(&old, src));
                self.x87_extended_compare(a, Some(b), quiet, before, step);
                // C0・C2・C3 は、状態語を 8 ビット下げると CF・PF・ZF の位置に来る。
                self.op(Instruction::LocalGet(self.x87.locals.tmp[0]));
                self.konst(STATUS_SHIFT.saturating_add(8));
                self.op(Instruction::I32ShrU);
                self.konst(u32::from(CONDITION >> 8));
                self.op(Instruction::I32And);
                self.yielded(k);
            }
            X87::CompareFlags { src, pop: _, quiet: _ } => {
                let (a, b) = (self.x87_st(&old, 0), self.x87_st(&old, src));
                // CF (小さい)、ZF (等しい)、大きいなら 0。
                self.konst(sake_cpu::Flags::CF);
                self.konst(sake_cpu::Flags::ZF);
                self.konst(0);
                self.x87_compare(a, Some(b), Instruction::F64Eq);
                self.op(Instruction::Select);
                self.x87_compare(a, Some(b), Instruction::F64Lt);
                self.op(Instruction::Select);
                self.yielded(k);
            }
            X87::Unary(unary) => {
                let a = self.x87_st(&old, 0);
                let value = self.x87_unary(unary, a, &mut next, before, step);
                put(&mut next, 0, value);
            }
            X87::Exchange(i) => {
                let (a, b) = (self.x87_st(&old, 0), self.x87_st(&old, i));
                put(&mut next, 0, b);
                put(&mut next, i, a);
            }
            X87::MoveIf { cond, src } => {
                let (a, b) = (self.x87_st(&old, 0), self.x87_st(&old, src));
                let value = self.x87_fresh();
                let l = self.x87.locals;
                let exponents = self.x87.plan.form.extended().then(|| (l.exponent(b), l.exponent(a), l.exponent(value)));
                for (b, a, value) in core::iter::once((b, a, value)).chain(exponents) {
                    self.op(Instruction::LocalGet(b));
                    self.op(Instruction::LocalGet(a));
                    self.x87_holds(cond, x.flags);
                    self.op(Instruction::Select);
                    self.op(Instruction::LocalSet(value));
                }
                put(&mut next, 0, value);
            }
            X87::StoreStatus(to) => {
                if !self.x87_status_word(&old, before, step) {
                    return;
                }
                match to {
                    StatusTo::Ax => self.yielded(k),
                    StatusTo::Mem(_) => return self.x87_store_word(x.addr, before, step, after, next),
                }
            }
            X87::StoreControl(_) => {
                self.op(Instruction::LocalGet(self.x87.locals.cw));
                return self.x87_store_word(x.addr, before, step, after, next);
            }
            X87::LoadControl(_) => self.x87_load_control(x.src, before, step),
            X87::Examine => {
                let a = self.x87_st(&old, 0);
                self.x87_float(Op::Examine, [Argument::Local(a), Argument::Zero], self.x87.locals.wide[0], before, step);
                self.x87_answered(CONDITIONS);
                Self::x87_known_c1(&mut next);
            }
            X87::Scale => {
                let value = self.x87_calculated((Op::Scale, true, C1_BIT), &old, &mut next, before, step);
                put(&mut next, 0, value);
            }
            X87::Remainder { nearest } => {
                let op = if nearest { Op::RemainderNearest } else { Op::Remainder };
                let value = self.x87_calculated((op, true, CONDITIONS), &old, &mut next, before, step);
                put(&mut next, 0, value);
            }
            X87::Math(which) => {
                // 二つの値を取る計算は ST(1) へ書いてから下ろす。
                let (op, to) = match which {
                    Math::Exp2Minus1 => (Op::Exp2Minus1, 0),
                    Math::Log2 => (Op::Log2, 1),
                    Math::Log2Plus1 => (Op::Log2Plus1, 1),
                    Math::Atan => (Op::Atan, 1),
                };
                let value = self.x87_calculated((op, to == 1, C1_BIT), &old, &mut next, before, step);
                put(&mut next, to, value);
            }
            X87::Trig(Function::Sin) => {
                let value = self.x87_calculated((Op::Sin, false, C1_BIT | C2), &old, &mut next, before, step);
                put(&mut next, 0, value);
            }
            X87::Trig(Function::Cos) => {
                let value = self.x87_calculated((Op::Cos, false, C1_BIT | C2), &old, &mut next, before, step);
                put(&mut next, 0, value);
            }
            X87::Trig(Function::Tan) => {
                let value = self.x87_calculated((Op::Tan, false, C1_BIT | C2), &old, &mut next, before, step);
                put(&mut next, 1, value);
                let one = self.x87_extended_constant(Constant::One);
                put(&mut next, 0, one);
            }
            X87::Trig(Function::SinCos) => {
                let a = self.x87_st(&old, 0);
                let l = self.x87.locals;
                let sin = self.x87_computed(Op::Sin, [Argument::Local(a), Argument::Zero], before, step);
                self.op(Instruction::LocalGet(l.tmp[0]));
                self.op(Instruction::LocalSet(l.tmp[1]));
                let cos = self.x87_computed(Op::Cos, [Argument::Local(a), Argument::Zero], before, step);
                // PE はどちらかの、C1 は余弦の答え。
                self.op(Instruction::LocalGet(l.tmp[1]));
                self.konst(u32::from(STATUS & EXCEPTIONS) << STATUS_SHIFT);
                self.op(Instruction::I32And);
                self.op(Instruction::LocalGet(l.tmp[0]));
                self.op(Instruction::I32Or);
                self.op(Instruction::LocalSet(l.tmp[0]));
                self.x87_answered(C1_BIT | C2);
                Self::x87_known_c1(&mut next);
                put(&mut next, 1, sin);
                put(&mut next, 0, cos);
            }
            X87::Extract => {
                let a = self.x87_st(&old, 0);
                let exponent = self.x87_computed(Op::Exponent, [Argument::Local(a), Argument::Zero], before, step);
                let significand = self.x87_computed(Op::Significand, [Argument::Local(a), Argument::Zero], before, step);
                put(&mut next, 1, exponent);
                put(&mut next, 0, significand);
            }
            X87::ClearExceptions => {
                let sw = self.x87.locals.sw;
                self.op(Instruction::LocalGet(sw));
                self.konst(!u32::from(EXCEPTIONS | STACK_FAULT));
                self.op(Instruction::I32And);
                self.op(Instruction::LocalSet(sw));
            }
            // 何もしない命令と、持ち上げない命令 (Lifted が包まない)。
            X87::Wait
            | X87::Nop
            | X87::Free { .. }
            | X87::IncrementTop
            | X87::DecrementTop
            | X87::StoreEnv(..)
            | X87::LoadEnv(..)
            | X87::Save(..)
            | X87::Restore(..)
            | X87::Init
            | X87::Legacy => {}
        }
        self.x87.track = next;
    }
}

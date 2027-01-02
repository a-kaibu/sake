//! 80 ビットの形の x87 の四則を Wasm の中で計算する道。64 ビットの精度で最も近い値へ丸め、両方の値と結果が正規化数の
//! ときは `env.float` を呼ばない。答え (値と [`crate::float::Answer::meta`]) は `env.float` と同じ形にする。

use sake_ssa::ir::Step;
use wasm_encoder::{BlockType, Instruction};

use super::extended::Argument;
use crate::float::{Op, STATUS_SHIFT};
use crate::tier::Tier;

/// まだ答えを作っていない印。`env.float` の答えはこの値にならない (断る答えは最上位のビットだけ)。
const UNANSWERED: u32 = u32::MAX;
/// 制御語の精度と丸めの欄。
const PRECISION_AND_ROUNDING: u32 = 0x0F00;
/// 64 ビットの精度で、最も近い値への丸め。
const EXTENDED_NEAREST: u32 = 0x0300;
/// 正規化数の指数の欄は 1 からこの数まで。
const NORMAL_EXPONENTS: u32 = 0x7FFE;
/// 状態語の PE と C1。
const PE: u32 = 0x20;
const C1: u32 = 0x200;

impl Tier<'_> {
    /// `a` と `b` の演算 `op` の新しい値の組。速い道の条件を満たせば `exact` が、正規化した仮数の上位と下位 (`product`)、
    /// 指数 (`tmp[1]`)、符号 (`sign`) を置き、丸めて答えにする。`exact` が答えを作れなければ指数の欄を範囲の外にする。
    #[flux_rs::spec(fn(&mut Self, Op, [u32; 2], Option<Step>, u32, F) -> u32)]
    pub(super) fn x87_inline<F: FnOnce(&mut Self)>(&mut self, op: Op, [a, b]: [u32; 2], before: Option<Step>, step: u32, exact: F) -> u32 {
        let l = self.x87.locals;
        let value = self.x87_fresh();
        let meta = l.tmp[0];
        self.konst(UNANSWERED);
        self.op(Instruction::LocalSet(meta));
        self.op(Instruction::LocalGet(l.cw));
        self.konst(PRECISION_AND_ROUNDING);
        self.op(Instruction::I32And);
        self.konst(EXTENDED_NEAREST);
        self.op(Instruction::I32Eq);
        self.x87_is_normal(a);
        self.op(Instruction::I32And);
        self.x87_is_normal(b);
        self.op(Instruction::I32And);
        self.op(Instruction::If(BlockType::Empty));
        exact(self);
        self.x87_rounded_answer(value);
        self.op(Instruction::End);
        self.op(Instruction::LocalGet(meta));
        self.konst(UNANSWERED);
        self.op(Instruction::I32Eq);
        self.op(Instruction::If(BlockType::Empty));
        self.x87_float(op, [Argument::Local(a), Argument::Local(b)], value, before, step);
        self.op(Instruction::End);
        self.x87_answered_exponent(value);
        value
    }

    /// 値の組 `value` が正規化数か (i32 を積む)。
    fn x87_is_normal(&mut self, value: u32) {
        let exponent = self.x87.locals.exponent(value);
        self.op(Instruction::LocalGet(exponent));
        self.konst(0x7FFF);
        self.op(Instruction::I32And);
        self.konst(1);
        self.op(Instruction::I32Sub);
        self.konst(NORMAL_EXPONENTS);
        self.op(Instruction::I32LtU);
        // 整数部のビット (最上位) が立つ。
        self.op(Instruction::LocalGet(value));
        self.op(Instruction::I64Const(0));
        self.op(Instruction::I64LtS);
        self.op(Instruction::I32And);
    }

    /// 指数 (`tmp[1]`) を 1 増やす。
    pub(super) fn x87_exponent_up(&mut self) {
        let exponent = self.x87.locals.tmp[1];
        self.op(Instruction::LocalGet(exponent));
        self.konst(1);
        self.op(Instruction::I32Add);
        self.op(Instruction::LocalSet(exponent));
    }

    /// 正規化した 128 ビットの仮数を 64 ビットへ丸め、指数が正規化数の範囲なら値の仮数と答えを置く。
    fn x87_rounded_answer(&mut self, value: u32) {
        let l = self.x87.locals;
        let [high, low, ..] = l.product;
        let (meta, exponent, up) = (l.tmp[0], l.tmp[1], l.round_up);
        // 切り上げるか: 下位が半分より大きいか、ちょうど半分で上位が奇数。
        self.op(Instruction::LocalGet(low));
        self.op(Instruction::I64Const(i64::MIN));
        self.op(Instruction::I64GtU);
        self.op(Instruction::LocalGet(low));
        self.op(Instruction::I64Const(i64::MIN));
        self.op(Instruction::I64Eq);
        self.op(Instruction::LocalGet(high));
        self.op(Instruction::I32WrapI64);
        self.op(Instruction::I32And);
        self.op(Instruction::I32Or);
        self.op(Instruction::LocalTee(up));
        self.op(Instruction::I64ExtendI32U);
        self.op(Instruction::LocalGet(high));
        self.op(Instruction::I64Add);
        self.op(Instruction::LocalTee(high));
        // 切り上げで仮数があふれたら (切り上げて 0 になる)、1.0 にして指数を増やす。打ち消しで 0 の和はここを通らない。
        self.op(Instruction::I64Eqz);
        self.op(Instruction::LocalGet(up));
        self.op(Instruction::I32And);
        self.op(Instruction::If(BlockType::Empty));
        self.op(Instruction::I64Const(i64::MIN));
        self.op(Instruction::LocalSet(high));
        self.x87_exponent_up();
        self.op(Instruction::End);
        self.op(Instruction::LocalGet(exponent));
        self.konst(1);
        self.op(Instruction::I32Sub);
        self.konst(NORMAL_EXPONENTS);
        self.op(Instruction::I32LtU);
        self.op(Instruction::If(BlockType::Empty));
        self.op(Instruction::LocalGet(high));
        self.op(Instruction::LocalSet(value));
        // 符号と指数に、PE (下位が 0 でない) と C1 (切り上げた) を上の欄に足す。
        self.op(Instruction::LocalGet(l.sign));
        self.op(Instruction::LocalGet(exponent));
        self.op(Instruction::I32Or);
        self.op(Instruction::LocalGet(low));
        self.op(Instruction::I64Const(0));
        self.op(Instruction::I64Ne);
        self.konst(PE << STATUS_SHIFT);
        self.op(Instruction::I32Mul);
        self.op(Instruction::I32Or);
        self.op(Instruction::LocalGet(up));
        self.konst(C1 << STATUS_SHIFT);
        self.op(Instruction::I32Mul);
        self.op(Instruction::I32Or);
        self.op(Instruction::LocalSet(meta));
        self.op(Instruction::End);
    }
}

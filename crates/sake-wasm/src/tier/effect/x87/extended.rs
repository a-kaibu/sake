//! 80 ビットの形の x87 の計算の部品 ([`Form::Extended`]): 丸めの要る計算を `env.float` ([`crate::float`]) に任せ、不正確 (PE) と
//! C1 を状態語の局所変数へすぐに入れる (倍精度の形のように遅延しない)。
//!
//! 入口が C1 の遅延していないこと ([`crate::abi::X87_C1`] が 0) と PM を隠していることを確かめるので、C1 はいつも状態語の
//! ビットにあり ([`C1::Entry`] の番号は 0)、PE はいつでも立ててよい。

use sake_cpu::Width;
use sake_cpu::f80::{F80, Integer, Rounding};
use sake_cpu::fpu::LazyC1;
use sake_cpu::inst::x87::{Arith, Constant, Operand, Real, Unary};
use sake_ssa::ir::{Step, Value};
use wasm_encoder::Instruction;

use super::{Bytes, C1_BIT, ordered};
use crate::abi::Code;
use crate::float::{Op, STATUS, STATUS_SHIFT};
use crate::tier::Tier;
use crate::tier::x87::{C1, Form, Track};

/// `env.float` に渡す値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Argument {
    /// 値の局所変数の組。
    Local(u32),
    /// メモリから読んだビット (32 ビットの欄、下位から)。
    Lanes([Value; 3]),
    /// +0 (使わない二つ目の値と、FTST の相手)。
    Zero,
}

impl Tier<'_> {
    /// `env.float` の演算 `op` を `a`・`b` で呼び、答えの値を i64 の局所変数 `value` へ、残り ([`crate::float::Answer::meta`]) を
    /// 作業用の局所変数へ置く。
    ///
    /// # 契約
    /// - 後: 呼び出しの命令を足し、不正確の他の例外が起きる答えなら `before` で Interpret で抜ける。状態語は変えない ([`Tier::x87_answered`] が入れる) @test(extended_blocks_run_the_same_as_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩みの番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Op, [Argument; 2], u32, Option<Step>, u32) -> ())]
    pub(super) fn x87_float(&mut self, op: Op, arguments: [Argument; 2], value: u32, before: Option<Step>, step: u32) {
        let l = self.x87.locals;
        let meta = l.tmp[0];
        self.konst(op.number());
        self.op(Instruction::LocalGet(l.cw));
        for argument in arguments {
            match argument {
                Argument::Local(value) => {
                    self.op(Instruction::LocalGet(value));
                    self.op(Instruction::LocalGet(l.exponent(value)));
                }
                Argument::Lanes([low, high, _]) => {
                    self.x87_lanes(low, matches!(op, Op::FromDouble | Op::FromInteger).then_some(high));
                    self.konst(0);
                }
                Argument::Zero => {
                    self.op(Instruction::I64Const(0));
                    self.konst(0);
                }
            }
        }
        // 80 ビットの形の部品は、頭が env.float を持つときだけ使う (Form::of)。
        self.op(match self.x87.plan.form {
            Form::Extended(float) => Instruction::Call(float),
            Form::Double => Instruction::Unreachable,
        });
        self.op(Instruction::LocalSet(meta));
        self.op(Instruction::LocalSet(value));
        // REFUSED は符号のビット。
        self.op(Instruction::LocalGet(meta));
        self.konst(0);
        self.op(Instruction::I32LtS);
        self.exit_if(before, step, Code::Interpret);
    }

    /// 直前の [`Tier::x87_float`] の答えの PE と条件の符号を状態語へ入れる (`changed` は命令が書く条件の符号)。
    ///
    /// # 契約
    /// - 後: sw の `changed` のビットを答えの同じビットにし、答えが不正確なら PE を立てる命令を足す。同じ答えで二度行っても同じ
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 状態語のビットはどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u16) -> ())]
    pub(super) fn x87_answered(&mut self, changed: u16) {
        let l = self.x87.locals;
        self.op(Instruction::LocalGet(l.sw));
        self.konst(!u32::from(changed));
        self.op(Instruction::I32And);
        self.op(Instruction::LocalGet(l.tmp[0]));
        self.konst(STATUS_SHIFT);
        self.op(Instruction::I32ShrU);
        self.konst(u32::from(STATUS));
        self.op(Instruction::I32And);
        self.op(Instruction::I32Or);
        self.op(Instruction::LocalSet(l.sw));
    }

    /// メモリから読んだ 32 ビットごとの値 `low` と `high` を i64 で積む。
    ///
    /// # 契約
    /// - 後: `low` を下位、`high` (`None` なら 0) を上位の 32 ビットにした i64 を積む命令を足す
    /// - 変える: self
    fn x87_lanes(&mut self, low: Value, high: Option<Value>) {
        self.value(low);
        self.op(Instruction::I64ExtendI32U);
        if let Some(high) = high {
            self.value(high);
            self.op(Instruction::I64ExtendI32U);
            self.op(Instruction::I64Const(32));
            self.op(Instruction::I64Shl);
            self.op(Instruction::I64Or);
        }
    }

    /// 演算 `op` の 80 ビットの結果を新しい値の組にする。
    ///
    /// # 契約
    /// - 後: x87_float の命令の後、答えの符号と指数を組の i32 へ置き、その組を返す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩みの番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Op, [Argument; 2], Option<Step>, u32) -> u32)]
    pub(super) fn x87_computed(&mut self, op: Op, arguments: [Argument; 2], before: Option<Step>, step: u32) -> u32 {
        let l = self.x87.locals;
        let value = self.x87_fresh();
        self.x87_float(op, arguments, value, before, step);
        self.op(Instruction::LocalGet(l.tmp[0]));
        self.konst(0xFFFF);
        self.op(Instruction::I32And);
        self.op(Instruction::LocalSet(l.exponent(value)));
        value
    }

    /// メモリの相手 `operand` の読んだ値 `src` を新しい値の組にする。
    ///
    /// # 契約
    /// - 後: 32・64・80 ビットの浮動小数点数と整数を 80 ビットの値にする命令を足す (SNaN と非正規化数なら抜ける)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩みの番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Operand, [Value; 3], Option<Step>, u32) -> u32)]
    pub(super) fn x87_extended_memory(&mut self, operand: Operand, src: [Value; 3], before: Option<Step>, step: u32) -> u32 {
        let op = match operand {
            Operand::Real(_, Real::F32) => Op::FromSingle,
            Operand::Real(_, Real::F64) => Op::FromDouble,
            Operand::Int(_, Integer::I16) => Op::FromShort,
            Operand::Int(_, Integer::I32) => Op::FromWord,
            Operand::Int(_, Integer::I64) => Op::FromInteger,
            // 80 ビットの値はそのまま (参照実行器も例外を起こさない)。
            Operand::Real(_, Real::F80) => {
                let value = self.x87_fresh();
                let [low, high, top] = src;
                self.x87_lanes(low, Some(high));
                self.op(Instruction::LocalSet(value));
                self.value(top);
                self.op(Instruction::LocalSet(self.x87.locals.exponent(value)));
                return value;
            }
            // 持ち上げない形 (BCD) と ST(i) は来ない (handled)。来れば命令の前で抜ける。
            Operand::Bcd(_) | Operand::St(_) => {
                self.exit(before, step, Code::Interpret);
                return self.x87_fresh();
            }
        };
        self.x87_computed(op, [Argument::Lanes(src), Argument::Zero], before, step)
    }

    /// 定数 `which` の新しい値の組。
    ///
    /// # 契約
    /// - 後: 制御語の丸めの方向で 64 ビットの仮数へ丸めた定数 ([`Constant::value`]) を値の組へ置く命令を足す @test(extended_blocks_run_the_same_as_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Constant) -> u32)]
    pub(super) fn x87_extended_constant(&mut self, which: Constant) -> u32 {
        let value = self.x87_fresh();
        let F80 { significand, sign_exponent } = which.value(Rounding::Down);
        self.op(Instruction::I64Const(significand.cast_signed()));
        // 仮数が一つ大きくなる丸めの方向 (ビットの位置は RC の番号)。
        let mut up = 0u32;
        for (bit, rounding) in [(1, Rounding::Nearest), (2, Rounding::Down), (4, Rounding::Up), (8, Rounding::Zero)] {
            if which.value(rounding).significand != significand {
                up |= bit;
            }
        }
        if up != 0 {
            self.konst(up);
            self.x87_push_rc();
            self.op(Instruction::I32ShrU);
            self.konst(1);
            self.op(Instruction::I32And);
            self.op(Instruction::I64ExtendI32U);
            self.op(Instruction::I64Add);
        }
        self.op(Instruction::LocalSet(value));
        self.konst(u32::from(sign_exponent));
        self.op(Instruction::LocalSet(self.x87.locals.exponent(value)));
        value
    }

    /// 四則 `op` を `a` と `b` に施した新しい値の組。
    ///
    /// # 契約
    /// - 後: 制御語の精度と丸めで計算し、PE と C1 を状態語へ入れる命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩みの番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Arith, u32, u32, Option<Step>, u32) -> u32)]
    pub(super) fn x87_extended_arith(&mut self, op: Arith, a: u32, b: u32, before: Option<Step>, step: u32) -> u32 {
        let (lazy, first, second) = ordered(op, a, b);
        let op = match lazy {
            LazyC1::Add => Op::Add,
            LazyC1::Sub => Op::Sub,
            LazyC1::Mul => Op::Mul,
            LazyC1::Div | LazyC1::Sqrt | LazyC1::Round | LazyC1::Single | LazyC1::Int(_) => Op::Div,
        };
        let value = self.x87_computed(op, [Argument::Local(first), Argument::Local(second)], before, step);
        self.x87_answered(C1_BIT);
        value
    }

    /// 一つの相手の演算 `unary` を `a` に施した新しい値の組。
    ///
    /// # 契約
    /// - 後: FCHS・FABS は符号のビットだけを変え、FSQRT・FRNDINT は計算して PE と C1 を状態語へ入れる命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩みの番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Unary, u32, Option<Step>, u32) -> u32)]
    pub(super) fn x87_extended_unary(&mut self, unary: Unary, a: u32, before: Option<Step>, step: u32) -> u32 {
        let l = self.x87.locals;
        let op = match unary {
            Unary::Negate | Unary::Abs => {
                let value = self.x87_fresh();
                self.op(Instruction::LocalGet(a));
                self.op(Instruction::LocalSet(value));
                self.op(Instruction::LocalGet(l.exponent(a)));
                let (mask, op) = if unary == Unary::Negate { (0x8000, Instruction::I32Xor) } else { (0x7FFF, Instruction::I32And) };
                self.konst(mask);
                self.op(op);
                self.op(Instruction::LocalSet(l.exponent(value)));
                return value;
            }
            Unary::Sqrt => Op::Sqrt,
            Unary::Round => Op::Round,
        };
        let value = self.x87_computed(op, [Argument::Local(a), Argument::Zero], before, step);
        self.x87_answered(C1_BIT);
        value
    }

    /// `a` と `b` (`None` なら 0) を比べた状態語の条件の符号 (C3・C2・C0) を、答えの残りに置く。
    ///
    /// # 契約
    /// - 後: 比べて、条件の符号を持つ答えを作業用の局所変数へ置く命令を足す。`unordered` なら静かな NaN でも抜けない (他の無効な演算と非正規化数は抜ける)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩みの番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Option<u32>, bool, Option<Step>, u32) -> ())]
    pub(super) fn x87_extended_compare(&mut self, a: u32, b: Option<u32>, unordered: bool, before: Option<Step>, step: u32) {
        let l = self.x87.locals;
        let op = if unordered { Op::CompareQuiet } else { Op::Compare };
        self.x87_float(op, [Argument::Local(a), b.map_or(Argument::Zero, Argument::Local)], l.wide[0], before, step);
    }

    /// FST・FIST のメモリの相手 `dst` へ書く値を `value` から作る。
    ///
    /// # 契約
    /// - 後: 制御語の丸め (truncate なら 0 への切り捨て) で変換し、書く値を返す命令を足す (不正確の他の例外なら抜ける)。PE と C1 は書いた後に x87_answered で入れる
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩みの番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Operand, bool, u32, Option<Step>, u32) -> Bytes)]
    pub(super) fn x87_extended_stored(&mut self, dst: Operand, truncate: bool, value: u32, before: Option<Step>, step: u32) -> Bytes {
        let l = self.x87.locals;
        let (word, wide) = (l.tmp[1], l.wide[0]);
        let integer = if truncate { Op::Truncate } else { Op::ToInteger };
        let (op, width) = match dst {
            Operand::Real(_, Real::F64) => (Op::ToDouble, None),
            Operand::Real(_, Real::F32) => (Op::ToSingle, Some(Width::W32)),
            Operand::Int(_, Integer::I16) => (integer(Integer::I16), Some(Width::W16)),
            Operand::Int(_, Integer::I32) => (integer(Integer::I32), Some(Width::W32)),
            Operand::Int(_, Integer::I64) => (integer(Integer::I64), None),
            // 80 ビットの値と ST(i) は呼ぶ側が分け、持ち上げない形 (BCD) は Lifted が包まない。来れば命令の前で抜ける。
            Operand::Real(_, Real::F80) | Operand::Bcd(_) | Operand::St(_) => {
                self.exit(before, step, Code::Interpret);
                return Bytes::Quad(wide);
            }
        };
        self.x87_float(op, [Argument::Local(value), Argument::Zero], wide, before, step);
        match width {
            None => Bytes::Quad(wide),
            Some(width) => {
                self.op(Instruction::LocalGet(wide));
                self.op(Instruction::I32WrapI64);
                self.op(Instruction::LocalSet(word));
                Bytes::Word(width, word)
            }
        }
    }

    /// 直前の丸めた命令の C1 が状態語のビットにあることにする。
    ///
    /// # 契約
    /// - 後: next.c1 が Entry (番号 0: 状態語のビット)
    /// - 変える: next.c1
    pub(super) const fn x87_known_c1(next: &mut Track) {
        next.c1 = C1::Entry;
    }
}

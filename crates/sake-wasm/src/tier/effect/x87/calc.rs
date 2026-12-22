//! 最適化の段の x87 の計算の部品: メモリの相手の変換、四則と一つの相手の演算と番人、比べる命令、FCMOVcc の条件、
//! FNSTSW の値、FLDCW。

use sake_cpu::Flags;
use sake_cpu::f80::Integer;
use sake_cpu::fpu::{Calc, LazyC1};
use sake_cpu::ieee::Size;
use sake_cpu::inst::x87::{Arith, MoveIf, Operand, Real, Unary};
use sake_ssa::ir::{Step, Value};
use wasm_encoder::Instruction;

use super::{ABOVE_MIN, BELOW_SINGLE, C0, C1, C1_BIT, C3, CF_ZF, CONDITION, DOUBLE_EXPONENT, DOUBLE_NORMALS, EXACT_BIAS, EXACT_SPAN, HALF_SINGLE, INFINITY, MAGNITUDE, Mode, SINGLE_EXPONENT, SINGLE_NORMALS, Second, Track, ZeroFrom, ordered};
use crate::abi::Code;
use crate::tier::Tier;
use crate::tier::x87::Form;

impl Tier<'_> {
    /// メモリの相手 `operand` の読んだ値 `src` (32 ビットの欄、下位から) を新しい f64 の局所変数にする。
    ///
    /// # 契約
    /// - 後: 浮動小数点数は 0 か正規化数でなければ `before` で Interpret で抜け、64 ビットの整数は ±2^53 の外なら抜け、値を新しい局所変数へ置いてその局所変数を返す命令を足す @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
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
    ///
    /// # 契約
    /// - 後: 丸めは最も近い値 (同じ近さなら偶数)。符号を除いたビットが 0x00800001 以上で無限大より小さければ真の i32 を積む命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 局所変数の番号はどの値でも (Wasm の命令を書くだけ)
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
    ///
    /// # 契約
    /// - 後: local = 0 の i32 を積む命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    pub(super) fn x87_is_zero(&mut self, local: u32) {
        self.op(Instruction::LocalGet(local));
        self.op(Instruction::F64Const(0.0.into()));
        self.op(Instruction::F64Eq);
    }

    /// `operands` を f64 で計算した結果 `r` を、ブロックの精度の結果にする: 単精度なら 24 ビットへ丸め直す。最小の正規化数より
    /// 大きい有限の値か、`zero` の規則で正確な 0 でなければ `before` で抜ける。
    ///
    /// 53 ビットへ丸めてから 24 ビットへ丸めた値が、一度に 24 ビットへ丸めた値と違いうるのは、53 ビットへ丸めた値がちょうど
    /// 単精度の二つの値の真ん中になるときだけ。どの値も 24 ビットなら、53 ≥ 2 × 24 + 2 なので違わない (真ん中なら正確)。
    ///
    /// # 契約
    /// - 後: 条件が成り立たないか、単精度で `r` が二つの値の真ん中なのに単精度で表せない `operands` があれば、`before` で Interpret で抜け、単精度なら r を丸めた値にする命令を足す @test(single_precision_results_round_once_like_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32], ZeroFrom, Option<Step>, u32) -> ())]
    fn x87_guard(&mut self, r: u32, operands: &[u32], zero: ZeroFrom, before: Option<Step>, step: u32) {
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
                self.x87_is_zero(b);
                self.op(Instruction::I32Or);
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩みの番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32], Option<Step>, u32) -> ())]
    fn x87_twice_rounded(&mut self, r: u32, operands: &[u32], before: Option<Step>, step: u32) {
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

    /// 四則 `op` を `a` (ST(0) か行き先) と `b` に施した結果の新しい局所変数。C1 を `next` に入れる。
    ///
    /// # 契約
    /// - 後: arith_ok を確かめ、f64 で計算し、番人 (足し算・引き算は 0 なら正確、掛け算はどちらかが 0、割り算は割られる数が 0 のときだけ 0 が正確) が外れれば抜ける命令を足す。C1 は遅延した演算 @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self, next.c1
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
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
    /// - 変える: self, next.c1
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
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
    ///
    /// # 契約
    /// - 後: a compare b の i32 を積む命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Option<u32>, Instruction) -> ())]
    pub(super) fn x87_compare(&mut self, a: u32, b: Option<u32>, compare: Instruction<'static>) {
        self.op(Instruction::LocalGet(a));
        match b {
            Some(b) => self.op(Instruction::LocalGet(b)),
            None => self.op(Instruction::F64Const(0.0.into())),
        }
        self.op(compare);
    }

    /// FCOM・FTST の形: `a` と `b` (`None` なら 0) を比べた C3・C0 を状態語へ入れる (C2 = 0)。
    ///
    /// # 契約
    /// - 後: sw の C3・C2・C0 を、小さいなら C0、等しいなら C3、大きいなら 0 (80 ビットの形で順序が無いなら三つとも) にする命令を足す @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Option<u32>, bool, Option<Step>, u32) -> ())]
    pub(super) fn x87_condition(&mut self, a: u32, b: Option<u32>, unordered: bool, before: Option<Step>, step: u32) {
        if self.x87.plan.form.extended() {
            self.x87_extended_compare(a, b, unordered, before, step);
            return self.x87_answered(CONDITION);
        }
        let sw = self.x87.locals.sw;
        self.op(Instruction::LocalGet(sw));
        self.konst(!u32::from(CONDITION));
        self.op(Instruction::I32And);
        self.konst(u32::from(C0));
        self.konst(0);
        self.x87_compare(a, b, Instruction::F64Lt);
        self.op(Instruction::Select);
        self.op(Instruction::I32Or);
        self.konst(u32::from(C3));
        self.konst(0);
        self.x87_compare(a, b, Instruction::F64Eq);
        self.op(Instruction::Select);
        self.op(Instruction::I32Or);
        self.op(Instruction::LocalSet(sw));
    }

    /// FCMOVcc の条件 `cond` が EFLAGS の値 `flags` で成り立つかを積む。
    ///
    /// # 契約
    /// - 後: CF・ZF・PF から条件の i32 の真偽を積む命令を足す @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self
    pub(super) fn x87_holds(&mut self, cond: MoveIf, flags: Value) {
        let (mask, negate) = match cond {
            MoveIf::Below => (Flags::CF, false),
            MoveIf::Equal => (Flags::ZF, false),
            MoveIf::BelowEqual => (CF_ZF, false),
            MoveIf::Unordered => (Flags::PF, false),
            MoveIf::NotBelow => (Flags::CF, true),
            MoveIf::NotEqual => (Flags::ZF, true),
            MoveIf::NotBelowEqual => (CF_ZF, true),
            MoveIf::NotUnordered => (Flags::PF, true),
        };
        self.value(flags);
        self.konst(mask);
        self.op(Instruction::I32And);
        if negate {
            self.op(Instruction::I32Eqz);
        }
    }

    /// FNSTSW の値 (状態語、TOP を含む) を積む。C1 が分からなければ (遅延している) 命令の前で抜ける。
    ///
    /// # 契約
    /// - 拒む: `old` の C1 が遅延した演算なら、必ず `before` で Interpret で抜けて後の x87 の命令を作らずに偽
    /// - 後: 周の入口の C1 が遅延していれば抜ける命令と、sw (C1 = 0 と分かっていれば C1 を落とす) に (TOP + off) mod 8 を 11 ずらして足した値を積む命令を足して真 @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, &Track, Option<Step>, u32) -> bool)]
    pub(super) fn x87_status_word(&mut self, old: &Track, before: Option<Step>, step: u32) -> bool {
        let l = self.x87.locals;
        match old.c1 {
            C1::Lazy { .. } => {
                self.exit(before, step, Code::Interpret);
                self.x87.track.dead = true;
                return false;
            }
            // 80 ビットの形の C1 はいつも状態語のビット。
            C1::Entry if self.x87.plan.form.extended() => {}
            C1::Entry => {
                self.op(Instruction::LocalGet(l.kind));
                self.exit_if(before, step, Code::Interpret);
            }
            C1::Zero => {}
        }
        self.op(Instruction::LocalGet(l.sw));
        if old.c1 == C1::Zero {
            self.konst(!u32::from(C1_BIT));
            self.op(Instruction::I32And);
        }
        self.op(Instruction::LocalGet(l.top));
        self.konst(u32::from(old.off));
        self.op(Instruction::I32Add);
        self.konst(7);
        self.op(Instruction::I32And);
        self.konst(11);
        self.op(Instruction::I32Shl);
        self.op(Instruction::I32Or);
        true
    }

    /// FLDCW: 読んだ値 `src` の書けるビットとビット 6 を制御語にする。PM を隠さないか、待っている例外ができるなら抜ける。
    ///
    /// # 契約
    /// - 後: 新しい制御語 (値 & 0x1F3F | 0x40) が PM を隠し、sw の例外が新しい制御語で全て隠れていれば cw を変えて arith_ok・single_ok を作り直し (周の中の確かめをやり直す)、でなければ `before` で Interpret で抜ける命令を足す @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, [Value; 3], Option<Step>, u32) -> ())]
    pub(super) fn x87_load_control(&mut self, src: [Value; 3], before: Option<Step>, step: u32) {
        let l = self.x87.locals;
        let word = l.tmp[1];
        let [low, ..] = src;
        self.value(low);
        self.konst(0x1F3F);
        self.op(Instruction::I32And);
        self.konst(0x40);
        self.op(Instruction::I32Or);
        self.op(Instruction::LocalTee(word));
        self.konst(0x20);
        self.op(Instruction::I32And);
        self.op(Instruction::I32Eqz);
        self.op(Instruction::LocalGet(l.sw));
        self.op(Instruction::LocalGet(word));
        self.konst(u32::MAX);
        self.op(Instruction::I32Xor);
        self.op(Instruction::I32And);
        self.konst(0x3F);
        self.op(Instruction::I32And);
        self.op(Instruction::I32Or);
        self.exit_if(before, step, Code::Interpret);
        self.op(Instruction::LocalGet(word));
        self.op(Instruction::LocalSet(l.cw));
        if let Form::Native(size) = self.x87.plan.form {
            self.x87_modes(size);
        }
        self.x87.arith_checked = false;
        self.x87.single_checked = false;
    }
}

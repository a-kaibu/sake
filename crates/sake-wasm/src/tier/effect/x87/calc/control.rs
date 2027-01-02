//! 条件、状態語、制御語の命令。

use sake_cpu::Flags;
use sake_cpu::inst::x87::MoveIf;
use sake_isa::QuietNan;
use sake_ssa::ir::{Step, Value};
use wasm_encoder::Instruction;
use crate::tier::effect::x87::{C0, C1, C1_BIT, C3, CF_ZF, CONDITION, Track};
use crate::abi::Code;
use crate::tier::Tier;
use crate::tier::x87::Form;

impl Tier<'_> {
    /// FCOM・FTST の形: `a` と `b` (`None` なら 0) を比べた C3・C0 を状態語へ入れる (C2 = 0)。
    ///
    /// # 契約
    /// - 後: sw の C3・C2・C0 を、小さいなら C0、等しいなら C3、大きいなら 0 (80 ビットの形で順序が無いなら三つとも) にする命令を足す @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    #[flux_rs::spec(fn(&mut Self, u32, Option<u32>, QuietNan, Option<Step>, u32) -> ())]
    pub(in crate::tier::effect::x87) fn x87_condition(&mut self, a: u32, b: Option<u32>, quiet: QuietNan, before: Option<Step>, step: u32) {
        if self.x87.plan.form.extended() {
            self.x87_extended_compare(a, b, quiet, before, step);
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
    pub(in crate::tier::effect::x87) fn x87_holds(&mut self, cond: MoveIf, flags: Value) {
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
    #[flux_rs::spec(fn(&mut Self, &Track, Option<Step>, u32) -> bool)]
    pub(in crate::tier::effect::x87) fn x87_status_word(&mut self, old: &Track, before: Option<Step>, step: u32) -> bool {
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
    #[flux_rs::spec(fn(&mut Self, [Value; 3], Option<Step>, u32) -> ())]
    pub(in crate::tier::effect::x87) fn x87_load_control(&mut self, src: [Value; 3], before: Option<Step>, step: u32) {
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

//! ブロックの入口で x87 の状態を読む。

use sake_cpu::ieee::Size;
use wasm_encoder::{BlockType, Instruction};
use crate::tier::x87::Form;
use crate::abi::self;
use crate::tier::Tier;
use super::{state};

impl Tier<'_> {
    /// 相対の欄 `slot` の物理的なレジスタの、x87 の部分の初めからの位置 ((入口の TOP + slot) mod 8 × 16) を積む。
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    pub(super) fn x87_reg_at(&mut self, slot: u32) {
        self.op(Instruction::LocalGet(self.x87.locals.top));
        self.konst(slot);
        self.op(Instruction::I32Add);
        self.konst(7);
        self.op(Instruction::I32And);
        self.konst(4);
        self.op(Instruction::I32Shl);
    }

    /// 相対のビット `mask` を物理的な並びへ回した値 ((mask × 257) << TOP >> 8、下位 8 ビット) を積む。
    #[flux_rs::spec(fn(&mut Self, u8) -> ())]
    pub(super) fn x87_rotated(&mut self, mask: u8) {
        self.konst(u32::from(mask).saturating_mul(257));
        self.op(Instruction::LocalGet(self.x87.locals.top));
        self.op(Instruction::I32Shl);
        self.konst(8);
        self.op(Instruction::I32ShrU);
        self.konst(0xFF);
        self.op(Instruction::I32And);
    }

    /// 入口: x87 の局所変数を状態の記憶から読み、前提を確かめ (結果を ok に置く)、読む欄の値を f64 にする。
    ///
    /// # 契約
    /// - 後: x87 の作用があれば、TOP・状態語・制御語・C1・FIP を局所変数へ読み、ok を「PM を隠し、待っている例外が無く、入口の形が前提どおりで、読む欄が倍精度で置いてある ([`abi::X87_F64`])」にし、arith_ok・single_ok・pe を置き、読む欄の値を home へ読む命令を足す @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    pub(in crate::tier) fn x87_entry(&mut self) {
        if !self.x87.plan.any {
            return;
        }
        let l = self.x87.locals;
        for (local, offset) in [(l.top, abi::X87_TOP), (l.sw, abi::X87_STATUS), (l.cw, abi::X87_CONTROL), (l.kind, abi::X87_C1), (l.ip, abi::X87_IP)] {
            self.konst(0);
            self.op(Instruction::I32Load(state(offset, 2)));
            self.op(Instruction::LocalSet(local));
        }
        for (local, offset) in [(l.c1_a, abi::X87_C1_A), (l.c1_b, abi::X87_C1_B)] {
            self.konst(0);
            self.op(Instruction::I64Load(state(offset, 3)));
            self.op(Instruction::LocalSet(local));
        }
        // PE。
        self.op(Instruction::LocalGet(l.sw));
        self.konst(5);
        self.op(Instruction::I32ShrU);
        self.konst(1);
        self.op(Instruction::I32And);
        self.op(Instruction::LocalSet(l.pe));
        match self.x87.plan.form {
            Form::Extended(float) => self.x87_settle_c1(float),
            Form::Native(size) => self.x87_modes(size),
        }
        // PM を隠していて、待っている例外が無い。
        self.op(Instruction::LocalGet(l.cw));
        self.konst(5);
        self.op(Instruction::I32ShrU);
        self.konst(1);
        self.op(Instruction::I32And);
        self.op(Instruction::LocalGet(l.sw));
        self.op(Instruction::LocalGet(l.cw));
        self.konst(u32::MAX);
        self.op(Instruction::I32Xor);
        self.op(Instruction::I32And);
        self.konst(0x3F);
        self.op(Instruction::I32And);
        self.op(Instruction::I32Eqz);
        self.op(Instruction::I32And);
        // 入口の形: 相対の並び = (空きの印 × 257) >> TOP。
        let needs = self.x87.plan.needs;
        self.konst(0);
        self.op(Instruction::I32Load(state(abi::X87_EMPTY, 2)));
        self.konst(257);
        self.op(Instruction::I32Mul);
        self.op(Instruction::LocalGet(l.top));
        self.op(Instruction::I32ShrU);
        self.op(Instruction::LocalTee(l.tmp[0]));
        self.konst(u32::from(needs.full));
        self.op(Instruction::I32And);
        self.op(Instruction::I32Eqz);
        self.op(Instruction::I32And);
        self.op(Instruction::LocalGet(l.tmp[0]));
        self.konst(u32::from(needs.empty));
        self.op(Instruction::I32And);
        self.konst(u32::from(needs.empty));
        self.op(Instruction::I32Eq);
        self.op(Instruction::I32And);
        if self.x87.plan.form.extended() {
            // C1 が状態語のビットにある (x87_settle_c1 が作れなければ、参照実行器が作ってから入り直す)。
            self.op(Instruction::LocalGet(l.kind));
            self.op(Instruction::I32Eqz);
            self.op(Instruction::I32And);
        } else if needs.loaded != 0 {
            // 読む欄が倍精度で置いてある: 相対の並び = (倍精度の印 × 257) >> TOP。
            self.konst(0);
            self.op(Instruction::I32Load(state(abi::X87_F64, 2)));
            self.konst(257);
            self.op(Instruction::I32Mul);
            self.op(Instruction::LocalGet(l.top));
            self.op(Instruction::I32ShrU);
            self.konst(u32::from(needs.loaded));
            self.op(Instruction::I32And);
            self.konst(u32::from(needs.loaded));
            self.op(Instruction::I32Eq);
            self.op(Instruction::I32And);
        }
        self.op(Instruction::LocalSet(l.ok));
        for (slot, home) in (0u32..).zip(l.home) {
            if needs.loaded & (1u8 << slot) != 0 {
                self.x87_load_slot(slot, home);
            }
        }
    }

    /// 制御語から、精度 `size` で計算するブロックの arith_ok と single_ok を作る (pe は置いてある)。
    pub(in crate::tier) fn x87_modes(&mut self, size: Size) {
        let l = self.x87.locals;
        let precision = match size {
            Size::Single => 0,
            Size::Double => 0x200,
        };
        for (local, mask, want) in [(l.arith_ok, 0xF00, precision), (l.single_ok, 0xC00, 0)] {
            self.op(Instruction::LocalGet(l.cw));
            self.konst(mask);
            self.op(Instruction::I32And);
            self.konst(want);
            self.op(Instruction::I32Eq);
            self.op(Instruction::LocalGet(l.pe));
            self.op(Instruction::I32And);
            self.op(Instruction::LocalSet(local));
        }
    }

    /// 相対の欄 `slot` の倍精度のビットを home へ読む。
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> ())]
    pub(super) fn x87_load_slot(&mut self, slot: u32, home: u32) {
        self.x87_reg_at(slot);
        if self.x87.plan.form.extended() {
            return self.x87_load_extended(slot, home);
        }
        self.op(Instruction::F64Load(state(abi::X87, 3)));
        self.op(Instruction::LocalSet(home));
    }

    /// 積んである位置のレジスタを、80 ビットの値として home へ読む (倍精度で置いてあれば 80 ビットの形にする)。
    ///
    /// # 契約
    /// - 前: 相対の欄 `slot` のレジスタの位置を積んである @caller
    /// - 後: 仮数を home へ、符号と指数を home の組の i32 へ置く命令を足す。[`abi::X87_F64`] のビットが立つ欄 (0 か倍精度の正規化数) は、同じ値の 80 ビットの形 ([`abi::exact_f64`] の逆) @test(extended_blocks_run_the_same_as_the_reference)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> ())]
    pub(super) fn x87_load_extended(&mut self, slot: u32, home: u32) {
        let l = self.x87.locals;
        let (exponent, wide) = (l.exponent(home), l.wide[0]);
        self.op(Instruction::LocalTee(l.tmp[0]));
        self.op(Instruction::I64Load(state(abi::X87, 3)));
        self.op(Instruction::LocalSet(home));
        self.op(Instruction::LocalGet(l.tmp[0]));
        self.op(Instruction::I32Load16U(state(abi::X87.saturating_add(8), 1)));
        self.op(Instruction::LocalSet(exponent));
        self.konst(0);
        self.op(Instruction::I32Load(state(abi::X87_F64, 2)));
        self.x87_rotated(1u8.unbounded_shl(slot));
        self.op(Instruction::I32And);
        self.op(Instruction::If(BlockType::Empty));
        self.op(Instruction::LocalGet(home));
        self.op(Instruction::LocalSet(wide));
        // 符号 (ビット 63) を下位の語の 15 ビット目へ、指数 (0 でなければ 0x3C00 を足す) をその下へ。
        self.op(Instruction::LocalGet(wide));
        self.op(Instruction::I64Const(48));
        self.op(Instruction::I64ShrU);
        self.op(Instruction::I32WrapI64);
        self.op(Instruction::LocalTee(exponent));
        self.konst(0x8000);
        self.op(Instruction::I32And);
        self.op(Instruction::LocalGet(exponent));
        self.konst(4);
        self.op(Instruction::I32ShrU);
        self.konst(0x7FF);
        self.op(Instruction::I32And);
        self.op(Instruction::LocalTee(exponent));
        self.konst(0x3C00);
        self.op(Instruction::I32Add);
        self.konst(0);
        self.op(Instruction::LocalGet(exponent));
        self.op(Instruction::Select);
        self.op(Instruction::I32Or);
        // 仮数は 11 ビット上げ、正規化数なら整数ビットを立てる。
        self.op(Instruction::LocalGet(wide));
        self.op(Instruction::I64Const(11));
        self.op(Instruction::I64Shl);
        self.op(Instruction::LocalGet(exponent));
        self.konst(0);
        self.op(Instruction::I32Ne);
        self.op(Instruction::I64ExtendI32U);
        self.op(Instruction::I64Const(63));
        self.op(Instruction::I64Shl);
        self.op(Instruction::I64Or);
        self.op(Instruction::LocalSet(home));
        self.op(Instruction::LocalSet(exponent));
        self.op(Instruction::End);
    }
}

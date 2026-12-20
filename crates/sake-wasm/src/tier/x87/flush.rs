//! 最適化の段の x87 の入口と抜け道: 状態の記憶の x87 の部分 ([`abi::X87`]) と局所変数の行き来。
//!
//! 80 ビットの値と f64 の変換: 0 は符号だけ、正規化数は指数を 0x3C00 ずらし、仮数の上位 52 ビットを写す (入口では、
//! 指数が倍精度の正規化数の範囲で仮数の最上位が 1、下位 11 ビットが 0 のときだけ正確)。

use sake_cpu::fpu::{C1 as C1_BIT, LazyC1};
use sake_ssa::ir::Step;
use wasm_encoder::{BlockType, Instruction};

use super::{C1, Fill, Plan, Second, Track};
use crate::abi::{self, Code};
use crate::emit::at;
use crate::tier::{DONE, Tier};

/// x87 の局所変数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::tier) struct Locals {
    /// 周の入口の TOP (i32。周を繰り返しても変わらない)。
    pub(in crate::tier) top: u32,
    /// 状態語の持つビット (i32)。
    pub(in crate::tier) sw: u32,
    /// 制御語 (i32)。
    pub(in crate::tier) cw: u32,
    /// 周の入口の C1 の演算の番号 (i32、[`abi::X87_C1`])。
    pub(in crate::tier) kind: u32,
    /// 周の入口の FIP (i32)。
    pub(in crate::tier) ip: u32,
    /// 入口の形と値を確かめたか (i32)。
    pub(in crate::tier) ok: u32,
    /// 四則と平方根を速い経路で計算できるか (i32: PE が立ち、53 ビットの精度・最も近い値への丸め)。
    pub(in crate::tier) arith_ok: u32,
    /// FST m32 を速い経路で行えるか (i32: PE が立ち、最も近い値への丸め)。
    pub(in crate::tier) single_ok: u32,
    /// PE が立っているか (i32: FIST・FRNDINT)。
    pub(in crate::tier) pe: u32,
    /// 作業用の i32。
    pub(in crate::tier) tmp: [u32; 4],
    /// RC を置く i32 の最初。
    pub(in crate::tier) rc_first: u32,
    /// 周の入口の C1 の一つ目・二つ目の値 (i64 のビット)。
    pub(in crate::tier) c1_a: u32,
    /// 周の入口の C1 の二つ目の値。
    pub(in crate::tier) c1_b: u32,
    /// 作業用の i64。
    pub(in crate::tier) wide: [u32; 2],
    /// 相対の欄ごとの周の入口の値 (f64)。入口で読む欄と、周を繰り返すなら周の中で書く欄だけが局所変数を持つ。ほかの欄は
    /// `u32::MAX` (読まない。読めば module の検証で落ちる)。
    pub(in crate::tier) home: [u32; 8],
    /// 新しい値の f64 の最初。
    pub(in crate::tier) value_first: u32,
}

/// i32 の局所変数の数 (RC を除く)。
pub(in crate::tier) const I32_LOCALS: u32 = 13;
/// i64 の局所変数の数。
pub(in crate::tier) const I64_LOCALS: u32 = 4;

impl Locals {
    /// i32 を `int` から、i64 を `wide` から、f64 を `real` から並べる (home を持つのは `homes` のビットの欄だけ)。
    ///
    /// # 契約
    /// - 後: i32 を int から I32_LOCALS + rcs 個、i64 を wide から I64_LOCALS 個、f64 を real から homes の欄の home、新しい値の順に Locals::reals 個
    ///
    /// 篩型で絞らない: 番号はどの値でも (飽和の足し算で並べるだけ)
    #[flux_rs::spec(fn(u32, u32, u32, u8) -> Locals)]
    pub(in crate::tier) fn new(int: u32, wide: u32, real: u32, homes: u8) -> Locals {
        let i = |n: u32| int.saturating_add(n);
        let w = |n: u32| wide.saturating_add(n);
        let r = |n: u32| real.saturating_add(n);
        let mut home = [u32::MAX; 8];
        let mut next = real;
        for (slot, at) in (0u32..).zip(&mut home) {
            if homes & (1u8 << slot) != 0 {
                *at = next;
                next = next.saturating_add(1);
            }
        }
        Locals {
            top: i(0),
            sw: i(1),
            cw: i(2),
            kind: i(3),
            ip: i(4),
            ok: i(5),
            arith_ok: i(6),
            single_ok: i(7),
            pe: i(8),
            tmp: [i(9), i(10), i(11), i(12)],
            rc_first: i(I32_LOCALS),
            c1_a: w(0),
            c1_b: w(1),
            wide: [w(2), w(3)],
            home,
            value_first: r(homes.count_ones()),
        }
    }

    /// f64 の局所変数の数。
    ///
    /// # 契約
    /// - 後: homes の欄の数 + values
    ///
    /// 篩型で絞らない: 個数はどの値でも (飽和の足し算)
    #[flux_rs::spec(fn(u32, u8) -> u32)]
    pub(in crate::tier) const fn reals(values: u32, homes: u8) -> u32 {
        values.saturating_add(homes.count_ones())
    }
}

/// 最適化の段の x87 の、翻訳の途中の状態。
#[derive(Clone, Copy, Debug)]
pub(in crate::tier) struct State {
    /// ブロックの見通し。
    pub(in crate::tier) plan: Plan,
    /// 局所変数。
    pub(in crate::tier) locals: Locals,
    /// 今の位置の分かっていること。
    pub(in crate::tier) track: Track,
    /// 周の中で入口の確かめを済ませたか。
    pub(in crate::tier) checked: bool,
    /// 周の中で (最後の FLDCW の後に) arith_ok を確かめたか。
    pub(in crate::tier) arith_checked: bool,
    /// single_ok を確かめたか。
    pub(in crate::tier) single_checked: bool,
    /// pe を確かめたか。
    pub(in crate::tier) pe_checked: bool,
    /// 次の新しい f64 の局所変数。
    pub(in crate::tier) next_value: u32,
    /// 次の RC の局所変数。
    pub(in crate::tier) next_rc: u32,
}

impl State {
    /// # 契約
    /// - 後: 周の入口の状態で、新しい局所変数を最初から使う
    pub(in crate::tier) const fn new(plan: Plan, locals: Locals) -> State {
        State { plan, locals, track: Track::START, checked: false, arith_checked: false, single_checked: false, pe_checked: false, next_value: locals.value_first, next_rc: locals.rc_first }
    }
}

/// 倍精度の仮数のビット。
const MANTISSA: i64 = (1 << 52) - 1;

/// # 契約
/// - 後: 状態の記憶の `offset` への揃え `align` の即値
///
/// 篩型で絞らない: 位置と揃えはどの値でも (Wasm の命令の引数を作るだけ)
#[flux_rs::spec(fn(u32, u32) -> wasm_encoder::MemArg)]
fn state(offset: u32, align: u32) -> wasm_encoder::MemArg {
    at(offset, align)
}

impl Tier<'_> {
    /// 相対の欄 `slot` の物理的なレジスタの、x87 の部分の初めからの位置 ((入口の TOP + slot) mod 8 × 16) を積む。
    ///
    /// # 契約
    /// - 後: 位置を積む命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn x87_reg_at(&mut self, slot: u32) {
        self.op(Instruction::LocalGet(self.x87.locals.top));
        self.konst(slot);
        self.op(Instruction::I32Add);
        self.konst(7);
        self.op(Instruction::I32And);
        self.konst(4);
        self.op(Instruction::I32Shl);
    }

    /// 相対のビット `mask` を物理的な並びへ回した値 ((mask × 257) << TOP >> 8、下位 8 ビット) を積む。
    ///
    /// # 契約
    /// - 後: 物理的な並びのビット (下位 8 ビット) を積む命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u8) -> ())]
    fn x87_rotated(&mut self, mask: u8) {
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
    /// - 前: x87 の作用がある @caller
    /// - 後: TOP・状態語・制御語・C1・FIP を局所変数へ読み、ok を「PM を隠し、待っている例外が無く、入口の形が前提どおりで、読む欄が倍精度で正確」にし、arith_ok・single_ok・pe を置き、読む欄の値を home へ読む命令を足す @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self.code
    pub(in crate::tier) fn x87_entry(&mut self) {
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
        self.x87_modes();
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
        self.op(Instruction::LocalSet(l.ok));
        for (slot, home) in (0u32..).zip(l.home) {
            if needs.loaded & (1u8 << slot) != 0 {
                self.x87_load_slot(slot, home);
            }
        }
    }

    /// 制御語から arith_ok と single_ok を作る (pe は置いてある)。
    ///
    /// # 契約
    /// - 後: arith_ok = pe かつ (cw & 0xF00) = 0x200、single_ok = pe かつ (cw & 0xC00) = 0 を置く命令を足す
    /// - 変える: self.code
    pub(in crate::tier) fn x87_modes(&mut self) {
        let l = self.x87.locals;
        for (local, mask, want) in [(l.arith_ok, 0xF00, 0x200), (l.single_ok, 0xC00, 0)] {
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

    /// 相対の欄 `slot` の 80 ビットの値を f64 にして home へ置き、正確に表せなければ ok を 0 にする。
    ///
    /// # 契約
    /// - 後: 0 か、指数が 0x3C01 から 0x43FE で仮数の最上位が 1・下位 11 ビットが 0 なら倍精度の値を home へ置く。他は ok を 0 にする命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> ())]
    fn x87_load_slot(&mut self, slot: u32, home: u32) {
        let l = self.x87.locals;
        let [at_local, sexp, exp, zero] = l.tmp;
        let sig = l.wide[0];
        self.x87_reg_at(slot);
        self.op(Instruction::LocalTee(at_local));
        self.op(Instruction::I64Load(state(abi::X87, 3)));
        self.op(Instruction::LocalSet(sig));
        self.op(Instruction::LocalGet(at_local));
        self.op(Instruction::I32Load16U(state(abi::X87.saturating_add(8), 1)));
        self.op(Instruction::LocalTee(sexp));
        self.konst(0x7FFF);
        self.op(Instruction::I32And);
        self.op(Instruction::LocalTee(exp));
        self.op(Instruction::I32Eqz);
        self.op(Instruction::LocalGet(sig));
        self.op(Instruction::I64Eqz);
        self.op(Instruction::I32And);
        self.op(Instruction::LocalSet(zero));
        // 正規化数で倍精度に収まるか。
        self.op(Instruction::LocalGet(sig));
        self.op(Instruction::I64Const(0));
        self.op(Instruction::I64LtS);
        self.op(Instruction::LocalGet(sig));
        self.op(Instruction::I64Const(0x7FF));
        self.op(Instruction::I64And);
        self.op(Instruction::I64Eqz);
        self.op(Instruction::I32And);
        self.op(Instruction::LocalGet(exp));
        self.konst(0x3C01);
        self.op(Instruction::I32Sub);
        self.konst(0x43FE - 0x3C01 + 1);
        self.op(Instruction::I32LtU);
        self.op(Instruction::I32And);
        self.op(Instruction::LocalGet(zero));
        self.op(Instruction::I32Or);
        self.op(Instruction::LocalGet(l.ok));
        self.op(Instruction::I32And);
        self.op(Instruction::LocalSet(l.ok));
        // 値: 符号 | (0 でなければ) 指数 − 0x3C00 と仮数の上位 52 ビット。
        self.op(Instruction::LocalGet(sexp));
        self.konst(0x8000);
        self.op(Instruction::I32And);
        self.op(Instruction::I64ExtendI32U);
        self.op(Instruction::I64Const(48));
        self.op(Instruction::I64Shl);
        self.op(Instruction::LocalGet(exp));
        self.konst(0x3C00);
        self.op(Instruction::I32Sub);
        self.op(Instruction::I64ExtendI32U);
        self.op(Instruction::I64Const(52));
        self.op(Instruction::I64Shl);
        self.op(Instruction::LocalGet(sig));
        self.op(Instruction::I64Const(11));
        self.op(Instruction::I64ShrU);
        self.op(Instruction::I64Const(MANTISSA));
        self.op(Instruction::I64And);
        self.op(Instruction::I64Or);
        self.op(Instruction::I64Const(0));
        self.op(Instruction::LocalGet(zero));
        self.op(Instruction::I32Eqz);
        self.op(Instruction::Select);
        self.op(Instruction::I64Or);
        self.op(Instruction::F64ReinterpretI64);
        self.op(Instruction::LocalSet(home));
    }

    /// f64 の局所変数 `value` を相対の欄 `slot` の物理的なレジスタへ 80 ビットの形で書く。
    ///
    /// # 契約
    /// - 前: value は 0 か倍精度の正規化数 @caller
    /// - 後: 仮数 (0 でなければ最上位の 1 と 52 ビットを 11 ずらしたもの) と符号・指数 (0 でなければ指数 + 0x3C00) を書く命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> ())]
    fn x87_store_slot(&mut self, slot: u32, value: u32) {
        let l = self.x87.locals;
        let bits = l.wide[1];
        let at_local = l.tmp[0];
        self.op(Instruction::LocalGet(value));
        self.op(Instruction::I64ReinterpretF64);
        self.op(Instruction::LocalSet(bits));
        self.x87_reg_at(slot);
        self.op(Instruction::LocalTee(at_local));
        self.op(Instruction::LocalGet(bits));
        self.op(Instruction::I64Const(11));
        self.op(Instruction::I64Shl);
        self.op(Instruction::I64Const(i64::MIN));
        self.op(Instruction::I64Or);
        self.op(Instruction::I64Const(0));
        self.x87_nonzero(bits);
        self.op(Instruction::Select);
        self.op(Instruction::I64Store(state(abi::X87, 3)));
        self.op(Instruction::LocalGet(at_local));
        self.op(Instruction::LocalGet(bits));
        self.op(Instruction::I64Const(48));
        self.op(Instruction::I64ShrU);
        self.op(Instruction::I32WrapI64);
        self.konst(0x8000);
        self.op(Instruction::I32And);
        self.op(Instruction::LocalGet(bits));
        self.op(Instruction::I64Const(52));
        self.op(Instruction::I64ShrU);
        self.op(Instruction::I32WrapI64);
        self.konst(0x7FF);
        self.op(Instruction::I32And);
        self.konst(0x3C00);
        self.op(Instruction::I32Add);
        self.konst(0);
        self.x87_nonzero(bits);
        self.op(Instruction::Select);
        self.op(Instruction::I32Or);
        self.op(Instruction::I32Store16(state(abi::X87.saturating_add(8), 1)));
    }

    /// i64 の局所変数 `bits` の倍精度の値が 0 でないか (符号を除いて) を積む。
    ///
    /// # 契約
    /// - 後: (bits << 1) ≠ 0 の i32 を積む命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn x87_nonzero(&mut self, bits: u32) {
        self.op(Instruction::LocalGet(bits));
        self.op(Instruction::I64Const(1));
        self.op(Instruction::I64Shl);
        self.op(Instruction::I64Const(0));
        self.op(Instruction::I64Ne);
    }

    /// 抜けるときに x87 の状態を記憶へ書く。`step` が `None` (周の入口) なら、前の周の終わりの状態 (局所変数の home などに
    /// 写してある) を、周を一度でも終えたときだけ書く。
    ///
    /// # 契約
    /// - 後: x87 の作用があれば、今の位置 (周の入口なら前の周の終わり) の x87 の状態 (周の中で書いた欄、空きの印、TOP、状態語、C1、FIP、制御語) を記憶へ書く命令を足す @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self.code
    pub(in crate::tier) fn x87_flush(&mut self, step: Option<Step>) {
        if !self.x87.plan.any {
            return;
        }
        if step.is_some() {
            let track = self.x87.track;
            self.x87_write(track);
        } else {
            self.op(Instruction::LocalGet(DONE));
            self.op(Instruction::I64Eqz);
            self.op(Instruction::I32Eqz);
            self.op(Instruction::If(BlockType::Empty));
            self.x87_write(Track::START);
            self.op(Instruction::End);
        }
    }

    /// 分かっていること `track` の位置の x87 の状態を記憶へ書く。
    ///
    /// # 契約
    /// - 後: x87_flush の書くもの (track の位置) を書く命令を足す
    /// - 変える: self.code
    fn x87_write(&mut self, track: Track) {
        let plan = self.x87.plan;
        let l = self.x87.locals;
        let loops = self.loops;
        let mut carried = Vec::new();
        for (slot, (value, home)) in (0u32..).zip(track.value.into_iter().zip(l.home)) {
            let b = 1u8 << slot;
            match value {
                Some(value) => self.x87_store_slot(slot, value),
                None if loops && plan.needs.written & b != 0 => carried.push((slot, home)),
                None => {}
            }
        }
        // 周の中でまだ書いていない欄は、前の周が書いていれば (周を一度でも終えていれば) home の値。
        if !carried.is_empty() {
            self.op(Instruction::LocalGet(DONE));
            self.op(Instruction::I64Eqz);
            self.op(Instruction::I32Eqz);
            self.op(Instruction::If(BlockType::Empty));
            for (slot, home) in carried {
                self.x87_store_slot(slot, home);
            }
            self.op(Instruction::End);
        }
        // 空きの印: 分かっている欄だけ変える。
        let (mut known, mut empty) = (0u8, 0u8);
        for (slot, fill) in (0u32..).zip(track.fill) {
            let b = 1u8 << slot;
            match fill {
                Fill::Entry => {}
                Fill::Full => known |= b,
                Fill::Empty => {
                    known |= b;
                    empty |= b;
                }
            }
        }
        if known != 0 {
            self.konst(0);
            self.konst(0);
            self.op(Instruction::I32Load(state(abi::X87_EMPTY, 2)));
            self.x87_rotated(known);
            self.konst(u32::MAX);
            self.op(Instruction::I32Xor);
            self.op(Instruction::I32And);
            self.x87_rotated(empty);
            self.op(Instruction::I32Or);
            self.op(Instruction::I32Store(state(abi::X87_EMPTY, 2)));
        }
        if track.off != 0 {
            self.konst(0);
            self.op(Instruction::LocalGet(l.top));
            self.konst(u32::from(track.off));
            self.op(Instruction::I32Add);
            self.konst(7);
            self.op(Instruction::I32And);
            self.op(Instruction::I32Store(state(abi::X87_TOP, 2)));
        }
        if plan.status {
            self.konst(0);
            self.op(Instruction::LocalGet(l.sw));
            if track.c1 == C1::Zero {
                self.konst(!u32::from(C1_BIT));
                self.op(Instruction::I32And);
            }
            self.op(Instruction::I32Store(state(abi::X87_STATUS, 2)));
            self.x87_write_c1(track.c1);
        }
        if plan.ip {
            self.konst(0);
            match track.ip {
                Some(ip) => self.konst(ip),
                None => self.op(Instruction::LocalGet(l.ip)),
            }
            self.op(Instruction::I32Store(state(abi::X87_IP, 2)));
        }
        if plan.control {
            self.konst(0);
            self.op(Instruction::LocalGet(l.cw));
            self.op(Instruction::I32Store(state(abi::X87_CONTROL, 2)));
        }
    }

    /// 遅延した C1 の欄 ([`abi::X87_C1`]・A・B) を書く。
    ///
    /// # 契約
    /// - 後: Zero なら番号 0、Lazy なら演算の番号と二つの値のビット、Entry なら周の入口の局所変数を書く命令を足す
    /// - 変える: self.code
    fn x87_write_c1(&mut self, c1: C1) {
        let l = self.x87.locals;
        self.konst(0);
        match c1 {
            C1::Zero => self.konst(0),
            C1::Lazy { op, .. } => self.konst(op.code()),
            C1::Entry => self.op(Instruction::LocalGet(l.kind)),
        }
        self.op(Instruction::I32Store(state(abi::X87_C1, 2)));
        match c1 {
            C1::Zero => {}
            C1::Lazy { op: _, a, b } => {
                self.konst(0);
                self.op(Instruction::LocalGet(a));
                self.op(Instruction::F64Store(state(abi::X87_C1_A, 3)));
                self.konst(0);
                self.x87_second(b);
                self.op(Instruction::I64Store(state(abi::X87_C1_B, 3)));
            }
            C1::Entry => {
                for (local, offset) in [(l.c1_a, abi::X87_C1_A), (l.c1_b, abi::X87_C1_B)] {
                    self.konst(0);
                    self.op(Instruction::LocalGet(local));
                    self.op(Instruction::I64Store(state(offset, 3)));
                }
            }
        }
    }

    /// 遅延した C1 の二つ目の値のビット (i64) を積む。
    ///
    /// # 契約
    /// - 後: 値は f64 のビット、RC は 0 から 3、定数はその値を i64 で積む命令を足す
    /// - 変える: self.code
    fn x87_second(&mut self, b: Second) {
        match b {
            Second::Value(local) => {
                self.op(Instruction::LocalGet(local));
                self.op(Instruction::I64ReinterpretF64);
            }
            Second::Rc(local) => {
                self.op(Instruction::LocalGet(local));
                self.op(Instruction::I64ExtendI32U);
            }
            Second::Fixed(value) => self.op(Instruction::I64Const(i64::from(value))),
        }
    }

    /// 次の周へ移る前に、周をまたぐ x87 の値を写す: C1 と FIP を入口の局所変数へ、周の中で書いた欄の値を home へ。
    ///
    /// # 契約
    /// - 前: 周の終わり (plan.loopable) @caller
    /// - 後: C1 が Zero なら番号 0 にして状態語の C1 を 0 に、Lazy なら番号と値のビット (home を書き換える前の値) を入口の局所変数へ写し、周の中で書いた欄の値を home へ (全て積んでから逆の順に)、FIP を変えたなら入口の局所変数へ写す命令を足す
    /// - 変える: self.code
    pub(in crate::tier) fn x87_again(&mut self) {
        if !self.x87.plan.any {
            return;
        }
        let track = self.x87.track;
        let l = self.x87.locals;
        // 遅延した C1 の値は周の中の値 (home を含む) を読むので、home を書き換える前に写す。
        match track.c1 {
            C1::Entry => {}
            C1::Zero => {
                self.konst(0);
                self.op(Instruction::LocalSet(l.kind));
                self.op(Instruction::LocalGet(l.sw));
                self.konst(!u32::from(C1_BIT));
                self.op(Instruction::I32And);
                self.op(Instruction::LocalSet(l.sw));
            }
            C1::Lazy { op, a, b } => {
                self.konst(op.code());
                self.op(Instruction::LocalSet(l.kind));
                self.op(Instruction::LocalGet(a));
                self.op(Instruction::I64ReinterpretF64);
                self.op(Instruction::LocalSet(l.c1_a));
                self.x87_second(b);
                self.op(Instruction::LocalSet(l.c1_b));
            }
        }
        let mut targets = Vec::new();
        for (value, home) in track.value.into_iter().zip(l.home) {
            if let Some(value) = value
                && value != home
            {
                self.op(Instruction::LocalGet(value));
                targets.push(home);
            }
        }
        for home in targets.into_iter().rev() {
            self.op(Instruction::LocalSet(home));
        }
        if let Some(ip) = track.ip {
            self.konst(ip);
            self.op(Instruction::LocalSet(l.ip));
        }
    }

    /// 周の中の最初の x87 の作用の前で、入口の確かめが成り立たなければ命令の前の状態で抜ける。
    ///
    /// # 契約
    /// - 後: 周の中で最初なら ok が 0 のとき `before` で Interpret で抜ける命令を足す。二つ目からは何も足さない
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Option<Step>, u32) -> ())]
    pub(in crate::tier) fn x87_enter(&mut self, before: Option<Step>, step: u32) {
        if self.x87.checked {
            return;
        }
        self.x87.checked = true;
        self.op(Instruction::LocalGet(self.x87.locals.ok));
        self.op(Instruction::I32Eqz);
        self.exit_if(before, step, Code::Interpret);
    }
}

/// 遅延した C1 の演算の番号の全てが 0 でない (0 は「状態語のビット」)。
const _: () = assert!(LazyC1::ALL[0].code() == 1, "番号は 1 から");

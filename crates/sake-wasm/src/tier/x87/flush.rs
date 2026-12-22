//! 最適化の段の x87 の入口と抜け道: 状態の記憶の x87 の部分 ([`abi::X87`]) と局所変数の行き来。
//!
//! 倍精度の形では、レジスタの値は倍精度のまま行き来する: 入口は [`abi::X87_F64`] のビットが立つ (ホストが倍精度に正確に収まる値を倍精度で置いた)
//! ことを確かめて倍精度のビットを読み、抜け道は倍精度のビットを書いてビットを立てる。80 ビットの形との変換はホスト
//! ([`abi::encode_x87`]・[`abi::decode_x87`]) だけが行う。80 ビットの形では、入口は倍精度で置いてある欄をその場で 80 ビットの形に
//! して読み、抜け道は 80 ビットの形を書いてビットを下ろす。

use sake_cpu::fpu::{C1 as C1_BIT, LazyC1};
use sake_cpu::ieee::Size;
use sake_ssa::ir::Step;
use wasm_encoder::{BlockType, Instruction};

use super::{C1, Fill, Form, Locals, Plan, Second, Track};
use crate::abi::{self, Code};
use crate::emit::at;
use crate::tier::{DONE, Tier};

/// 最適化の段の x87 の、翻訳の途中の状態。
#[derive(Clone, Debug)]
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
    /// 値が単精度で正確に表せると分かっている f64 の局所変数 (一度だけ書くものだけを入れる。home は入れない)。
    pub(in crate::tier) singles: Vec<u32>,
}

impl State {
    /// # 契約
    /// - 後: 周の入口の状態で、新しい局所変数を最初から使う
    pub(in crate::tier) const fn new(plan: Plan, locals: Locals) -> State {
        State { plan, locals, track: Track::START, checked: false, arith_checked: false, single_checked: false, pe_checked: false, next_value: locals.value_first, next_rc: locals.rc_first, singles: Vec::new() }
    }
}

/// 値を書いた相対の欄 (ビット i が欄 i)。
///
/// 欄へ値を書く [`Tier::x87_store_slot`] はこれを受け取って欄を足して返し、[`Tier::x87_mark_written`] が受け取って
/// [`abi::X87_F64`] のビットを、倍精度のビットを書いたなら立て、80 ビットの形を書いたなら下ろす。印を合わせずに捨てると
/// コンパイルが通らない (`unused_must_use` は deny) ので、ホストと次のブロックが別の形として読む誤りを書けない。
#[must_use = "値を書いた欄は x87_mark_written で印を合わせる"]
struct Written(u8);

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
    /// - 後: x87 の作用があれば、TOP・状態語・制御語・C1・FIP を局所変数へ読み、ok を「PM を隠し、待っている例外が無く、入口の形が前提どおりで、読む欄が倍精度で置いてある ([`abi::X87_F64`])」にし、arith_ok・single_ok・pe を置き、読む欄の値を home へ読む命令を足す @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self.code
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

    /// 倍精度の形のブロックが遅延した C1 を、`env.float` (番号 `float`) に作らせて状態語へ入れる。
    ///
    /// # 契約
    /// - 後: kind が 0 でなければ、演算の番号と二つの値のビットから作った C1 を sw へ入れ、kind を 0 (知らない番号なら 1) にする命令を足す @test(a_deferred_c1_is_settled_at_the_entry_of_an_extended_block)
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 関数の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn x87_settle_c1(&mut self, float: u32) {
        let l = self.x87.locals;
        self.op(Instruction::LocalGet(l.kind));
        self.op(Instruction::If(BlockType::Empty));
        self.konst(crate::float::Op::LazyC1.number());
        self.op(Instruction::LocalGet(l.kind));
        for value in [l.c1_a, l.c1_b] {
            self.op(Instruction::LocalGet(value));
            self.konst(0);
        }
        self.op(Instruction::Call(float));
        self.op(Instruction::LocalSet(l.tmp[0]));
        self.op(Instruction::Drop);
        self.op(Instruction::LocalGet(l.sw));
        self.konst(!u32::from(C1_BIT));
        self.op(Instruction::I32And);
        self.op(Instruction::LocalGet(l.tmp[0]));
        self.konst(crate::float::STATUS_SHIFT);
        self.op(Instruction::I32ShrU);
        self.konst(u32::from(C1_BIT));
        self.op(Instruction::I32And);
        self.op(Instruction::I32Or);
        self.op(Instruction::LocalSet(l.sw));
        // REFUSED は最上位のビット。
        self.op(Instruction::LocalGet(l.tmp[0]));
        self.konst(31);
        self.op(Instruction::I32ShrU);
        self.op(Instruction::LocalSet(l.kind));
        self.op(Instruction::End);
    }

    /// 制御語から、精度 `size` で計算するブロックの arith_ok と single_ok を作る (pe は置いてある)。
    ///
    /// # 契約
    /// - 後: arith_ok = pe かつ (cw & 0xF00) が倍精度なら 0x200、単精度なら 0、single_ok = pe かつ (cw & 0xC00) = 0 を置く命令を足す
    /// - 変える: self.code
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
    ///
    /// # 契約
    /// - 前: 倍精度の形なら、欄が倍精度で置いてあるかを ok が確かめる (置いてなければ値は使わずに抜ける) @caller
    /// - 後: 倍精度の形なら物理的なレジスタの初めの 8 バイトを f64 として、80 ビットの形なら x87_load_extended の値を home へ置く命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> ())]
    fn x87_load_slot(&mut self, slot: u32, home: u32) {
        self.x87_reg_at(slot);
        if self.x87.plan.form.extended() {
            return self.x87_load_extended(slot, home);
        }
        self.op(Instruction::F64Load(state(abi::X87, 3)));
        self.op(Instruction::LocalSet(home));
    }

    /// 値の局所変数 `value` を相対の欄 `slot` の物理的なレジスタへその形で書き、書いた欄を `written` に足す
    /// ([`abi::X87_F64`] のビットは [`Tier::x87_mark_written`] が合わせる)。
    ///
    /// # 契約
    /// - 前: 倍精度の形なら value は 0 か倍精度の正規化数 @caller
    /// - 後: 物理的なレジスタの初めの 8 バイトへ value のビットを (80 ビットの形なら続く 2 バイトへ符号と指数も) 書く命令を足し、written に slot を足して返す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 局所変数・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32, Written) -> Written)]
    fn x87_store_slot(&mut self, slot: u32, value: u32, written: Written) -> Written {
        self.x87_reg_at(slot);
        self.op(Instruction::LocalGet(value));
        if self.x87.plan.form.extended() {
            self.op(Instruction::I64Store(state(abi::X87, 3)));
            self.x87_reg_at(slot);
            self.op(Instruction::LocalGet(self.x87.locals.exponent(value)));
            self.op(Instruction::I32Store16(state(abi::X87.saturating_add(8), 1)));
        } else {
            self.op(Instruction::F64Store(state(abi::X87, 3)));
        }
        Written(written.0 | 1u8.checked_shl(slot).unwrap_or(0))
    }

    /// 積んである位置のレジスタを、80 ビットの値として home へ読む (倍精度で置いてあれば 80 ビットの形にする)。
    ///
    /// # 契約
    /// - 前: 相対の欄 `slot` のレジスタの位置を積んである @caller
    /// - 後: 仮数を home へ、符号と指数を home の組の i32 へ置く命令を足す。[`abi::X87_F64`] のビットが立つ欄 (0 か倍精度の正規化数) は、同じ値の 80 ビットの形 ([`abi::exact_f64`] の逆) @test(extended_blocks_run_the_same_as_the_reference)
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 局所変数・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> ())]
    fn x87_load_extended(&mut self, slot: u32, home: u32) {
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
        self.x87_rotated(1u8.checked_shl(slot).unwrap_or(0));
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

    /// 欄 `written` の物理的なレジスタを、書いた形 (倍精度か 80 ビット) で置いたことにする。
    ///
    /// # 契約
    /// - 後: written が空でなければ [`abi::X87_F64`] に written を物理的な並びへ回したビットを、倍精度の形なら足し、80 ビットの形なら除く命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 欄の印はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Written) -> ())]
    fn x87_mark_written(&mut self, written: Written) {
        let Written(mask) = written;
        if mask == 0 {
            return;
        }
        self.konst(0);
        self.konst(0);
        self.op(Instruction::I32Load(state(abi::X87_F64, 2)));
        self.x87_rotated(mask);
        if self.x87.plan.form.extended() {
            self.konst(u32::MAX);
            self.op(Instruction::I32Xor);
            self.op(Instruction::I32And);
        } else {
            self.op(Instruction::I32Or);
        }
        self.op(Instruction::I32Store(state(abi::X87_F64, 2)));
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
        let mut stored = Written(0);
        for (slot, (value, home)) in (0u32..).zip(track.value.into_iter().zip(l.home)) {
            let b = 1u8 << slot;
            match value {
                Some(value) => stored = self.x87_store_slot(slot, value, stored),
                None if loops && plan.needs.written & b != 0 => carried.push((slot, home)),
                None => {}
            }
        }
        self.x87_mark_written(stored);
        // 周の中でまだ書いていない欄は、前の周が書いていれば (周を一度でも終えていれば) home の値。
        if !carried.is_empty() {
            self.op(Instruction::LocalGet(DONE));
            self.op(Instruction::I64Eqz);
            self.op(Instruction::I32Eqz);
            self.op(Instruction::If(BlockType::Empty));
            let mut written = Written(0);
            for (slot, home) in carried {
                written = self.x87_store_slot(slot, home, written);
            }
            self.x87_mark_written(written);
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
                if self.x87.plan.form.extended() {
                    self.op(Instruction::LocalGet(l.exponent(value)));
                    targets.push(l.exponent(home));
                }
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

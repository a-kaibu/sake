//! 最適化の段の SSE のパックの浮動小数点の作用: Wasm の SIMD (v128 の f32x4・f64x2) の命令で四つ (倍精度は二つ) の
//! 欄を一度に計算する。
//!
//! 欄ごとの条件はスカラー ([`super::float`]) と同じで、全ての欄で成り立つときだけ自ら計算する (どれかの欄が例外の
//! フラグを変えうるなら、XMM も MXCSR も変えずに命令の前の状態で参照実行器へ抜ける)。条件も v128 のまま欄ごとに
//! 比べ、`all_true` で一度に確かめる。
//!
//! 式をまとめる: パックの計算が書いた XMM は v128 の写しの局所変数 ([`crate::tier::xmm::Plan::vectors`]) にだけ
//! 置き、次のパックの計算はそこから直に読む (半分の局所変数から v128 を組み立て直さず、半分へ書き戻しもしない)。
//! 半分の局所変数へは、半分を使う作用の前と周の終わりに一度だけ戻す (`settle_halves`)。抜け道は写しから記憶へ
//! 書く (`flush_halves`)。半分の局所変数を他の作用が書けば写しは古くなる (`wrote_half` が印を消す)。
//!
//! MIN・MAX: SSE の `min(a, b)` は `a < b ? a : b` (NaN と 0 どうしは `b`) で、Wasm の `pmin(b, a)` (`a < b ? a : b`)
//! と同じ。MAX は `pmax(b, a)` (`b < a ? a : b`)。入力が NaN か非正規化数なら IE・DE なので抜ける。結果は入力の一つ。

use sake_cpu::ieee::Size;
use sake_ssa::ir::{Arith, Step, Value};
use wasm_encoder::Instruction;

use super::super::Tier;
use super::super::xmm::{ScalarFact, Vector, half};
use super::guard::{Operands, Relation, Shape, relation};
use crate::abi;
use crate::emit::at;

/// 32 ビットの値 `bits` を四つの欄に並べた v128 の定数。
///
/// # 契約
/// - 後: 四つの 32 ビットの欄が全て `bits` の値
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(u32) -> i128)]
pub(super) const fn splat32(bits: u32) -> i128 {
    let [a, b, c, d] = bits.to_le_bytes();
    i128::from_le_bytes([a, b, c, d, a, b, c, d, a, b, c, d, a, b, c, d])
}

/// 64 ビットの値 `bits` を二つの欄に並べた v128 の定数。
///
/// # 契約
/// - 後: 二つの 64 ビットの欄が共に `bits` の値
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(u64) -> i128)]
pub(super) const fn splat64(bits: u64) -> i128 {
    let [a, b, c, d, e, f, g, h] = bits.to_le_bytes();
    i128::from_le_bytes([a, b, c, d, e, f, g, h, a, b, c, d, e, f, g, h])
}

/// パックの演算の v128 の形。
enum Operation {
    /// 二つ目のオペランドだけの命令 (平方根)。
    Unary(Instruction<'static>),
    /// 二つのオペランドの命令 (一つ目、二つ目の順に積む)。
    Binary(Instruction<'static>),
    /// 二つ目、一つ目の順に積む命令 (MIN・MAX の pmin・pmax)。
    Swapped(Instruction<'static>),
    /// 欄ごとの比較 (結果は欄のマスク)。
    Compare(Relation),
}

/// 演算 `op` の v128 の形。
///
/// # 契約
/// - 後: 大きさ `size` の add・sub・mul・div・sqrt と、MIN は pmin、MAX は pmax (オペランドを入れ替える)、比較は NaN でない欄の間の比べる命令
const fn operation(op: Arith, size: Size) -> Operation {
    match (op, size) {
        (Arith::Add, Size::Single) => Operation::Binary(Instruction::F32x4Add),
        (Arith::Sub, Size::Single) => Operation::Binary(Instruction::F32x4Sub),
        (Arith::Mul, Size::Single) => Operation::Binary(Instruction::F32x4Mul),
        (Arith::Div, Size::Single) => Operation::Binary(Instruction::F32x4Div),
        (Arith::Sqrt, Size::Single) => Operation::Unary(Instruction::F32x4Sqrt),
        (Arith::Min, Size::Single) => Operation::Swapped(Instruction::F32x4PMin),
        (Arith::Max, Size::Single) => Operation::Swapped(Instruction::F32x4PMax),
        (Arith::Add, Size::Double) => Operation::Binary(Instruction::F64x2Add),
        (Arith::Sub, Size::Double) => Operation::Binary(Instruction::F64x2Sub),
        (Arith::Mul, Size::Double) => Operation::Binary(Instruction::F64x2Mul),
        (Arith::Div, Size::Double) => Operation::Binary(Instruction::F64x2Div),
        (Arith::Sqrt, Size::Double) => Operation::Unary(Instruction::F64x2Sqrt),
        (Arith::Min, Size::Double) => Operation::Swapped(Instruction::F64x2PMin),
        (Arith::Max, Size::Double) => Operation::Swapped(Instruction::F64x2PMax),
        (Arith::Compare(predicate), _) => Operation::Compare(relation(predicate, Shape::Packed(size))),
    }
}

impl Tier<'_> {
    /// XMM `xmm` の v128 の写しの局所変数。写しが古ければ、二つの半分の局所変数から組み立てて写しへ置く。
    ///
    /// # 契約
    /// - 前: XMM `xmm` はパックの計算が書くか直に読む (写しがある) @caller
    /// - 後: 写しが古ければ半分から組み立てて置く命令を足して新しいと記し、写しの局所変数の番号を返す (割り当てが無ければ u32::MAX: 検証が module を拒む)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (局所変数の割り当てを辿るので絞らない)
    #[flux_rs::spec(fn(&mut Self, u8) -> u32)]
    pub(super) fn vector_of(&mut self, xmm: u8) -> u32 {
        let local = self.xmm.vectors.get(usize::from(xmm & 7)).copied().flatten().unwrap_or(u32::MAX);
        let mark = 1u8 << (xmm & 7);
        if self.vec_valid & mark == 0 {
            self.op(Instruction::LocalGet(self.half_local(half(xmm, 0))));
            self.op(Instruction::I64x2Splat);
            self.op(Instruction::LocalGet(self.half_local(half(xmm, 2))));
            self.op(Instruction::I64x2ReplaceLane(1));
            self.op(Instruction::LocalSet(local));
            self.vec_valid |= mark;
        }
        local
    }

    /// パックの計算の作業用の v128 の局所変数 `index` (0 は二つ目のオペランド、1 は結果)。
    ///
    /// # 契約
    /// - 前: `index` は VECTOR_WORK より小さく、ブロックは v128 の写しを使う @caller
    /// - 後: 作業用の局所変数の番号
    ///
    /// 篩型で絞らない: 番号はどの値でも (局所変数の割り当てを辿るので絞らない)
    #[flux_rs::spec(fn(&Self, u32) -> u32)]
    pub(super) const fn vector_work(&self, index: u32) -> u32 {
        match self.xmm.work {
            Some(work) => work.saturating_add(index),
            None => u32::MAX,
        }
    }

    /// 作用 `k` の二つ目のオペランド (値 `src`) の v128 の局所変数と、XMM を直に読むならその番号。
    ///
    /// # 契約
    /// - 前: 値 `src` は計算してある (直に読むなら読み出しの作用は値を作らない) @caller
    /// - 後: XMM を直に読むならその写し、でなければ受け渡しの領域か四つの値から組み立てた作業用の局所変数 0 と、直に読む XMM の番号を返す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, [Value; 4]) -> (u32, Option<u8>))]
    pub(super) fn vector_source(&mut self, k: u32, src: [Value; 4]) -> (u32, Option<u8>) {
        match usize::try_from(k).ok().and_then(|k| self.xmm.vector.get(k).copied()).flatten() {
            Some(Vector::Xmm(reg)) => return (self.vector_of(reg), Some(reg)),
            Some(Vector::Scratch) => {
                self.konst(0);
                self.op(Instruction::V128Load(at(abi::SCRATCH, 4)));
            }
            None => {
                for (lane, value) in (0u8..).zip(src) {
                    self.value(value);
                    self.op(if lane == 0 { Instruction::I32x4Splat } else { Instruction::I32x4ReplaceLane(lane) });
                }
            }
        }
        let work = self.vector_work(0);
        self.op(Instruction::LocalSet(work));
        (work, None)
    }

    /// パックの浮動小数点の計算 (作用 `k`、命令 `step` の中): XMM `dst` の欄ごとに `dst op src`。どれかの欄が例外の
    /// フラグを変えうるなら命令の前の状態 `before` で参照実行器へ抜ける。
    ///
    /// # 契約
    /// - 前: 二つ目のオペランドの値 `src` は計算してある (直に読むなら読み出しの作用は値を作らない) @caller
    /// - 後: 全ての欄でスカラーと同じ条件が成り立てば v128 で計算して XMM `dst` の二つの半分と写しを書き、正規化数か 0 と記す。成り立たなければ XMM も MXCSR も変えずに `before` で Interpret で抜ける @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier) @test(packed_sse_runs_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, (Arith, Size, u8, [Value; 4]), Option<Step>, u32) -> ())]
    pub(super) fn packed(&mut self, k: u32, (op, size, dst, src): (Arith, Size, u8, [Value; 4]), before: Option<Step>, step: u32) {
        // 比較は、番人を通る入力では例外が起きず MXCSR に依らない。
        let mask = matches!(op, Arith::Compare(_));
        if !mask {
            self.require_fast_mxcsr(before, step);
        }
        let r = self.vector_work(1);
        let known = |tier: &Self, xmm: u8| tier.vec_known.get(usize::from(xmm & 7)).copied().flatten() == Some(size);
        let a = self.vector_of(dst);
        let a_known = known(self, dst);
        let (b, reg) = self.vector_source(k, src);
        let same = reg.is_some_and(|reg| reg & 7 == dst & 7);
        let b_known = reg.is_some_and(|reg| known(self, reg));
        match operation(op, size) {
            Operation::Unary(instruction) => {
                self.op(Instruction::LocalGet(b));
                self.op(instruction);
            }
            Operation::Binary(instruction) | Operation::Compare(Relation::Test(instruction)) => {
                self.op(Instruction::LocalGet(a));
                self.op(Instruction::LocalGet(b));
                self.op(instruction);
            }
            Operation::Swapped(instruction) => {
                self.op(Instruction::LocalGet(b));
                self.op(Instruction::LocalGet(a));
                self.op(instruction);
            }
            Operation::Compare(Relation::Always(holds)) => self.op(Instruction::V128Const(if holds { -1 } else { 0 })),
        }
        self.op(Instruction::LocalSet(r));
        // 入力の条件は、この周のパックの計算が作った XMM と、一つ目と同じ二つ目なら確かめない。
        self.guard(Shape::Packed(size), op, Operands { a, b, r, a_known, b_known, same }, before, step);
        self.op(Instruction::LocalGet(r));
        self.set_vector(dst, (!mask).then_some(size));
    }

    /// スタックの上の v128 を XMM `dst` の値にする。写しへだけ置き、半分の局所変数へは使う作用の前か周の終わりで戻す
    /// (settle_halves)。抜け道は写しから書く (flush_halves)。`known` は、全ての欄が正規化数か 0 と分かっている精度。
    ///
    /// # 契約
    /// - 前: XMM `dst` は写しがある。`known` があれば、全ての欄はその精度で正規化数か 0 @caller
    /// - 後: 写しへ置く命令を足し、二つの半分を書いて `known` の範囲と記し、写しを半分より新しいと記す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u8, Option<Size>) -> ())]
    pub(super) fn set_vector(&mut self, dst: u8, known: Option<Size>) {
        self.op(Instruction::LocalSet(self.xmm.vectors.get(usize::from(dst & 7)).copied().flatten().unwrap_or(u32::MAX)));
        let mark = 1u8 << (dst & 7);
        for lane in [0u8, 2] {
            let at = half(dst, lane);
            self.xmm_dirty |= super::super::xmm::bit(at);
            self.set_xmm_fact(at, known.map(|size| ScalarFact { size, from_i32: false }));
        }
        self.vec_valid |= mark;
        self.vec_stale |= mark;
        if let Some(slot) = self.vec_known.get_mut(usize::from(dst & 7)) {
            *slot = known;
        }
    }
}

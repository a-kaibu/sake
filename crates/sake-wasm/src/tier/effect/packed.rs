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
use super::guard::{Operands, Shape};
use crate::abi;
use crate::emit::at;

/// 欄の大きさごとの v128 の命令と定数。
struct Lanes {
    abs: Instruction<'static>,
    ge: Instruction<'static>,
    lt: Instruction<'static>,
    eq: Instruction<'static>,
    /// 最小の正規化数を全ての欄に。
    min_normal: Instruction<'static>,
    /// 無限大を全ての欄に。
    infinity: Instruction<'static>,
}

/// 32 ビットの値 `bits` を四つの欄に並べた v128 の定数。
///
/// # 契約
/// - 後: 四つの 32 ビットの欄が全て `bits` の値
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(u32) -> i128)]
const fn splat32(bits: u32) -> i128 {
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
const fn splat64(bits: u64) -> i128 {
    let [a, b, c, d, e, f, g, h] = bits.to_le_bytes();
    i128::from_le_bytes([a, b, c, d, e, f, g, h, a, b, c, d, e, f, g, h])
}

/// 大きさ `size` の v128 の命令と定数。
///
/// # 契約
/// - 後: 単精度は f32x4、倍精度は f64x2 の命令と定数
const fn lanes(size: Size) -> Lanes {
    match size {
        Size::Single => Lanes {
            abs: Instruction::F32x4Abs,
            ge: Instruction::F32x4Ge,
            lt: Instruction::F32x4Lt,
            eq: Instruction::F32x4Eq,
            min_normal: Instruction::V128Const(splat32(f32::MIN_POSITIVE.to_bits())),
            infinity: Instruction::V128Const(splat32(f32::INFINITY.to_bits())),
        },
        Size::Double => Lanes {
            abs: Instruction::F64x2Abs,
            ge: Instruction::F64x2Ge,
            lt: Instruction::F64x2Lt,
            eq: Instruction::F64x2Eq,
            min_normal: Instruction::V128Const(splat64(f64::MIN_POSITIVE.to_bits())),
            infinity: Instruction::V128Const(splat64(f64::INFINITY.to_bits())),
        },
    }
}

/// パックの演算の v128 の形。
enum Operation {
    /// 二つ目のオペランドだけの命令 (平方根)。
    Unary(Instruction<'static>),
    /// 二つのオペランドの命令 (一つ目、二つ目の順に積む)。
    Binary(Instruction<'static>),
    /// 二つ目、一つ目の順に積む命令 (MIN・MAX の pmin・pmax)。
    Swapped(Instruction<'static>),
}

/// 演算 `op` の v128 の形。
///
/// # 契約
/// - 後: 大きさ `size` の add・sub・mul・div・sqrt と、MIN は pmin、MAX は pmax (オペランドを入れ替える)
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
    fn vector_of(&mut self, xmm: u8) -> u32 {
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

    /// 局所変数 `local` の欄ごとに、0 か最小の正規化数以上の大きさ (無限大を含む) かの v128 を積む (非正規化数と NaN の
    /// 欄は 0)。
    ///
    /// # 契約
    /// - 後: |x| が最小の正規化数以上か x が 0 の欄が全て 1 の v128 を積む命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Size, u32) -> ())]
    pub(super) fn lanes_not_denormal(&mut self, size: Size, local: u32) {
        let l = lanes(size);
        self.op(Instruction::LocalGet(local));
        self.op(l.abs);
        self.op(l.min_normal);
        self.op(l.ge);
        self.lanes_zero(size, local);
        self.op(Instruction::V128Or);
    }

    /// 局所変数 `local` の欄ごとに、正規化数かの v128 を積む。
    ///
    /// # 契約
    /// - 後: |x| が最小の正規化数以上で無限大より小さい欄が全て 1 の v128 を積む命令を足す (NaN の欄は 0)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Size, u32) -> ())]
    pub(super) fn lanes_normal(&mut self, size: Size, local: u32) {
        let l = lanes(size);
        self.op(Instruction::LocalGet(local));
        self.op(l.abs.clone());
        self.op(l.min_normal);
        self.op(l.ge);
        self.op(Instruction::LocalGet(local));
        self.op(l.abs);
        self.op(l.infinity);
        self.op(l.lt);
        self.op(Instruction::V128And);
    }

    /// 局所変数 `local` の欄ごとに、0 (+0 か -0) かの v128 を積む。
    ///
    /// # 契約
    /// - 後: x == 0 の欄が全て 1 の v128 を積む命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Size, u32) -> ())]
    pub(super) fn lanes_zero(&mut self, size: Size, local: u32) {
        let l = lanes(size);
        self.op(Instruction::LocalGet(local));
        self.op(Instruction::V128Const(0));
        self.op(l.eq);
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
        self.require_fast_mxcsr(before, step);
        let work = self.xmm.work.unwrap_or(u32::MAX);
        let (b_work, r) = (work, work.saturating_add(1));
        let known = |tier: &Self, xmm: u8| tier.vec_known.get(usize::from(xmm & 7)).copied().flatten() == Some(size);
        let a = self.vector_of(dst);
        let a_known = known(self, dst);
        let source = usize::try_from(k).ok().and_then(|k| self.xmm.vector.get(k).copied()).flatten();
        let (b, b_known, same) = match source {
            Some(Vector::Xmm(reg)) if reg & 7 == dst & 7 => (a, a_known, true),
            Some(Vector::Xmm(reg)) => {
                let local = self.vector_of(reg);
                (local, known(self, reg), false)
            }
            Some(Vector::Scratch) => {
                self.konst(0);
                self.op(Instruction::V128Load(at(abi::SCRATCH, 4)));
                self.op(Instruction::LocalSet(b_work));
                (b_work, false, false)
            }
            None => {
                for (lane, value) in (0u8..).zip(src) {
                    self.value(value);
                    self.op(if lane == 0 { Instruction::I32x4Splat } else { Instruction::I32x4ReplaceLane(lane) });
                }
                self.op(Instruction::LocalSet(b_work));
                (b_work, false, false)
            }
        };
        match operation(op, size) {
            Operation::Unary(instruction) => {
                self.op(Instruction::LocalGet(b));
                self.op(instruction);
            }
            Operation::Binary(instruction) => {
                self.op(Instruction::LocalGet(a));
                self.op(Instruction::LocalGet(b));
                self.op(instruction);
            }
            Operation::Swapped(instruction) => {
                self.op(Instruction::LocalGet(b));
                self.op(Instruction::LocalGet(a));
                self.op(instruction);
            }
        }
        self.op(Instruction::LocalSet(r));
        // 入力の条件は、この周のパックの計算が作った XMM と、一つ目と同じ二つ目なら確かめない。
        self.guard(Shape::Packed(size), op, Operands { a, b, r, a_known, b_known, same }, before, step);
        // 確定: 結果は写しへだけ置き、半分の局所変数へは使う作用の前か周の終わりで戻す (settle_halves)。抜け道は
        // 写しから書く (flush_halves)。
        self.op(Instruction::LocalGet(r));
        self.op(Instruction::LocalSet(a));
        let mark = 1u8 << (dst & 7);
        for lane in [0u8, 2] {
            let at = half(dst, lane);
            self.xmm_dirty |= super::super::xmm::bit(at);
            self.set_xmm_fact(at, Some(ScalarFact { size, from_i32: false }));
        }
        self.vec_valid |= mark;
        self.vec_stale |= mark;
        if let Some(slot) = self.vec_known.get_mut(usize::from(dst & 7)) {
            *slot = Some(size);
        }
    }
}

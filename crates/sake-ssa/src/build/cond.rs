//! 条件の判定。

use sake_cpu::alu::Cond;
use sake_cpu::Flags;
use crate::ir::{Bin, Lazy, LazyKind, LazyOp, Value};
use crate::isa::Isa;
use super::Builder;

impl<M: Isa> Builder<M> {
    /// 条件 (0 か 1)。
    ///
    /// # 契約
    /// - 後: 条件 `cond` が EFLAGS の値 `flags` で成り立つか (0 か 1) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    pub(crate) fn cond(&mut self, cond: Cond, flags: Value) -> Value {
        match cond {
            Cond::O => self.flag(flags, Flags::OF),
            Cond::No => self.flag_clear(flags, Flags::OF),
            Cond::B => self.flag(flags, Flags::CF),
            Cond::Ae => self.flag_clear(flags, Flags::CF),
            Cond::E => self.flag(flags, Flags::ZF),
            Cond::Ne => self.flag_clear(flags, Flags::ZF),
            Cond::S => self.flag(flags, Flags::SF),
            Cond::Ns => self.flag_clear(flags, Flags::SF),
            Cond::P => self.flag(flags, Flags::PF),
            Cond::Np => self.flag_clear(flags, Flags::PF),
            Cond::Be => self.below_or_equal(flags),
            Cond::A => {
                let be = self.below_or_equal(flags);
                self.not1(be)
            }
            Cond::L => self.less(flags),
            Cond::Ge => {
                let less = self.less(flags);
                self.not1(less)
            }
            Cond::Le => self.less_or_equal(flags),
            Cond::G => {
                let le = self.less_or_equal(flags);
                self.not1(le)
            }
        }
    }

    /// EFLAGS の値 `flags` のビット `flag` が 0 か (0 か 1)。
    #[flux_rs::spec(fn(&mut Self, Value, u32) -> Value)]
    pub(super) fn flag_clear(&mut self, flags: Value, flag: u32) -> Value {
        let one = self.flag(flags, flag);
        self.not1(one)
    }

    /// CF = 1 または ZF = 1。
    pub(super) fn below_or_equal(&mut self, flags: Value) -> Value {
        let cf = self.flag(flags, Flags::CF);
        let zf = self.flag(flags, Flags::ZF);
        self.bin(Bin::Or, cf, zf)
    }

    /// SF ≠ OF。
    pub(super) fn less(&mut self, flags: Value) -> Value {
        let sf = self.flag(flags, Flags::SF);
        let of = self.flag(flags, Flags::OF);
        self.bin(Bin::Xor, sf, of)
    }

    /// ZF = 1 または SF ≠ OF。
    pub(super) fn less_or_equal(&mut self, flags: Value) -> Value {
        let zf = self.flag(flags, Flags::ZF);
        let less = self.less(flags);
        self.bin(Bin::Or, zf, less)
    }
}


use crate::flags::{Carry, carry_bit, lazy_result, truncated};

/// 遅延した形の演算のフラグで、条件 `cond` が成り立つか (0 か 1)。式は使うビットの分だけ作る。
///
/// # 契約
/// - 前: lazy が今の EFLAGS を表す @caller
/// - 後: cond が EFLAGS で成り立つか (0 か 1) @test(lifted_blocks_and_their_rewrites_match_the_reference)
pub(crate) fn cond_lazy<M: Isa, B: crate::build::Breadth>(b: &mut Builder<M>, cond: Cond, lazy: Lazy<LazyOp<B>>, carry: Carry<B>) -> Option<Value> {
    let width = lazy.op.width;
    // SUB/CMP の比較条件は、引き算やフラグの式を作らず直接の比較で書ける:
    // ZF は a == b、SF xor OF は a <s b、CF は a <u b (CF を残す演算は CF がこの演算のものでない)。
    // <= は反対向きの < の否定。
    // CF を残す演算 (DEC) は結果をレジスタに書くので、ZF は結果と 0 の比較のほうが短い。
    if lazy.op.kind == LazyKind::Sub {
        let carryless = !lazy.op.keeps_carry;
        let direct = match cond {
            Cond::E => carryless.then_some((Bin::Eq, true, false)),
            Cond::Ne => carryless.then_some((Bin::Eq, true, true)),
            Cond::B => carryless.then_some((Bin::Ult, true, false)),
            Cond::Ae => carryless.then_some((Bin::Ult, true, true)),
            Cond::A => carryless.then_some((Bin::Ult, false, false)),
            Cond::Be => carryless.then_some((Bin::Ult, false, true)),
            Cond::L => Some((Bin::Slt, true, false)),
            Cond::Ge => Some((Bin::Slt, true, true)),
            Cond::G => Some((Bin::Slt, false, false)),
            Cond::Le => Some((Bin::Slt, false, true)),
            Cond::O | Cond::No | Cond::S | Cond::Ns | Cond::P | Cond::Np => None,
        };
        if let Some((op, forward, invert)) = direct {
            let (x, y) = if forward { (lazy.a, lazy.b) } else { (lazy.b, lazy.a) };
            let (x, y) = if width.fills::<M::Word>() {
                (x, y)
            } else if op == Bin::Slt {
                (b.sign_extend(width, x), b.sign_extend(width, y))
            } else {
                (b.bin_c(Bin::And, x, width.cover()), b.bin_c(Bin::And, y, width.cover()))
            };
            let predicate = b.bin(op, x, y);
            return Some(if invert { b.not1(predicate) } else { predicate });
        }
    }
    let zero = b.c(M::Word::from(0));
    let cf = |b: &mut Builder<M>| carry_bit::<M, B>(b, carry, lazy);
    let zf = |b: &mut Builder<M>| {
        let r = lazy_result::<M, B>(b, lazy);
        b.bin(Bin::Eq, r, zero)
    };
    let sf = |b: &mut Builder<M>| {
        let r = lazy_result::<M, B>(b, lazy);
        b.msb(width, r)
    };
    let pf = |b: &mut Builder<M>| {
        let r = lazy_result::<M, B>(b, lazy);
        let mut x = b.bin_n(Bin::And, r, 0xFF);
        for by in [4, 2, 1] {
            let shifted = b.bin_n(Bin::Shr, x, by);
            x = b.bin(Bin::Xor, x, shifted);
        }
        let odd = b.bin_n(Bin::And, x, 1);
        b.not1(odd)
    };
    let of = |b: &mut Builder<M>| match lazy.op.kind {
        // 論理演算と SAR は OF が 0 (SAR では未定義だが、この参照実行器は 0 を書く)。
        LazyKind::Logic | LazyKind::Sar => zero,
        LazyKind::Add | LazyKind::Sub | LazyKind::Adc | LazyKind::Sbb => {
            let (a, bb) = (truncated::<M, B>(b, width, lazy.a), truncated::<M, B>(b, width, lazy.b));
            let r = lazy_result::<M, B>(b, lazy);
            let (first, second) = if matches!(lazy.op.kind, LazyKind::Add | LazyKind::Adc) {
                (b.bin(Bin::Xor, a, r), b.bin(Bin::Xor, bb, r))
            } else {
                (b.bin(Bin::Xor, a, bb), b.bin(Bin::Xor, a, r))
            };
            let both = b.bin(Bin::And, first, second);
            b.msb(width, both)
        }
        LazyKind::Shl => {
            // 結果の最上位と押し出されたキャリーが違えば立つ。
            let r = lazy_result::<M, B>(b, lazy);
            let top = b.msb(width, r);
            let carry = carry_bit::<M, B>(b, Carry::Op(lazy), lazy);
            b.bin(Bin::Xor, top, carry)
        }
        LazyKind::Shr => {
            // 元の値の最上位。
            let a = truncated::<M, B>(b, width, lazy.a);
            b.msb(width, a)
        }
    };
    let value = match cond {
        Cond::E => zf(b),
        Cond::Ne => {
            let one = zf(b);
            b.not1(one)
        },
        Cond::B => cf(b),
        Cond::Ae => {
            let one = cf(b);
            b.not1(one)
        },
        Cond::S => sf(b),
        Cond::Ns => {
            let one = sf(b);
            b.not1(one)
        },
        Cond::O => of(b),
        Cond::No => {
            let one = of(b);
            b.not1(one)
        },
        Cond::P => pf(b),
        Cond::Np => {
            let one = pf(b);
            b.not1(one)
        },
        Cond::Be => {
            let (c, z) = (cf(b), zf(b));
            b.bin(Bin::Or, c, z)
        }
        Cond::A => {
            let (c, z) = (cf(b), zf(b));
            let be = b.bin(Bin::Or, c, z);
            b.not1(be)
        }
        Cond::L => {
            let (s, o) = (sf(b), of(b));
            b.bin(Bin::Xor, s, o)
        }
        Cond::Ge => {
            let (s, o) = (sf(b), of(b));
            let l = b.bin(Bin::Xor, s, o);
            b.not1(l)
        }
        Cond::Le => {
            let (z, s, o) = (zf(b), sf(b), of(b));
            let l = b.bin(Bin::Xor, s, o);
            b.bin(Bin::Or, z, l)
        }
        Cond::G => {
            let (z, s, o) = (zf(b), sf(b), of(b));
            let l = b.bin(Bin::Xor, s, o);
            let le = b.bin(Bin::Or, z, l);
            b.not1(le)
        }
    };
    Some(value)
}

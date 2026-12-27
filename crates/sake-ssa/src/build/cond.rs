//! 条件の判定。

use sake_cpu::alu::Cond;
use sake_cpu::Flags;
use crate::ir::{Bin, Lazy, LazyKind, LazyOp, Value};
use crate::isa::Isa;
use super::{Breadth, Builder};

impl<M: Isa> Builder<M> {
    /// 借りなしの SUB/CMP が残した比較条件。EFLAGS の値・遅延記録は変えない。
    ///
    /// # 契約
    /// - 前: lazy が今の EFLAGS を表す @caller
    /// - 拒む: CF を引き継ぐ、SUB でない、または比較以外の条件なら None
    /// - 後: operand の幅で比較し、cond が EFLAGS で成り立つか (0 か 1) を返す @test(sake-wasm::differential compiler::sub_predicates_keep_flags_and_fault_boundaries)
    pub(crate) fn sub_predicate(&mut self, cond: Cond, lazy: Lazy<LazyOp<impl Breadth>>) -> Option<Value> {
        if lazy.op.kind != LazyKind::Sub || lazy.op.keeps_carry {
            return None;
        }
        // CF = a <u b、ZF = a == b、SF xor OF = a <s b。<= は反対向きの < の否定。
        let (op, forward, invert) = match cond {
            Cond::E => (Bin::Eq, true, false),
            Cond::Ne => (Bin::Eq, true, true),
            Cond::B => (Bin::Ult, true, false),
            Cond::Ae => (Bin::Ult, true, true),
            Cond::A => (Bin::Ult, false, false),
            Cond::Be => (Bin::Ult, false, true),
            Cond::L => (Bin::Slt, true, false),
            Cond::Ge => (Bin::Slt, true, true),
            Cond::G => (Bin::Slt, false, false),
            Cond::Le => (Bin::Slt, false, true),
            Cond::O | Cond::No | Cond::S | Cond::Ns | Cond::P | Cond::Np => return None,
        };
        let (a, b) = if forward { (lazy.a, lazy.b) } else { (lazy.b, lazy.a) };
        let width = lazy.op.width;
        let (a, b) = if width.fills::<M::Word>() {
            (a, b)
        } else if op == Bin::Slt {
            (self.sign_extend(width, a), self.sign_extend(width, b))
        } else {
            (self.bin_c(Bin::And, a, width.cover()), self.bin_c(Bin::And, b, width.cover()))
        };
        let predicate = self.bin(op, a, b);
        Some(if invert { self.not1(predicate) } else { predicate })
    }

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

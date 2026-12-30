//! フラグの直接の読み書きと、回数と ZF で分岐する命令。

use sake_cpu::Flags;
use sake_cpu::alu::Cond;
use sake_cpu::inst::{FlagOp, LoopKind};
use sake_num::{Absent, OrAbsent as _};

use crate::build::{Breadth, Builder};
use crate::ir::{Bin, Value};
use crate::isa::Isa;

use super::{Carry, Rep, Status};

impl<B: Breadth> Status<B> {
    /// LAHF が AH に入れる値。
    pub(crate) fn low_byte<M: Isa>(&mut self, b: &mut Builder<M>) -> Value {
        let flags = self.materialize::<M>(b);
        let low = b.bin_n(Bin::And, flags, Flags::LAHF);
        b.bin_n(Bin::Or, low, 2)
    }

    /// CLC・STC・CMC・CLD・STD。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じに CF か DF だけを変える @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(crate) fn flag_op<M: Isa>(&mut self, b: &mut Builder<M>, op: FlagOp) {
        let (carry, direction) = (M::Word::from(Flags::CF), M::Word::from(Flags::DF));
        let (bin, mask) = match op {
            FlagOp::Clc => (Bin::And, !carry),
            FlagOp::Cld => (Bin::And, !direction),
            FlagOp::Stc => (Bin::Or, carry),
            FlagOp::Std => (Bin::Or, direction),
            FlagOp::Cmc => (Bin::Xor, carry),
        };
        let before = self.materialize::<M>(b);
        let next = b.bin_c(bin, before, mask);
        self.rep = Rep::Value(next);
        self.env = next;
        self.carry = Carry::Value(next);
    }

    /// LOOP・LOOPE・LOOPNE が、減らした回数 `left` で分岐するか。
    pub(crate) fn loops<M: Isa>(&mut self, b: &mut Builder<M>, kind: LoopKind, left: Value) -> Value {
        let ended = b.bin_n(Bin::Eq, left, 0);
        let more = b.not1(ended);
        let zf = match self.before {
            Rep::Lazy { lazy, carry, .. } => crate::build::cond_lazy(b, Cond::E, lazy, carry).absent_with(Absent::Declined, || {
                let flags = self.materialize::<M>(b);
                b.flag(flags, Flags::ZF)
            }),
            Rep::Value(value) => b.flag(value, Flags::ZF),
        };
        match kind {
            LoopKind::Loope => b.bin(Bin::And, more, zf),
            LoopKind::Loopne => {
                let clear = b.not1(zf);
                b.bin(Bin::And, more, clear)
            }
            LoopKind::Loop | LoopKind::Jecxz => more,
        }
    }
}

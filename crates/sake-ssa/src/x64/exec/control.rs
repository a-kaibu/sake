//! 分岐と繰り返しの命令。

use sake_x64::inst::{AddrSize, Branch, LoopKind, Op, Stack, Target};
use sake_x64::{Reg, RegRef, Width, canonical};
use crate::ir::{Bin, Value};
use crate::x64::Effect;
use super::{Exec};

impl Exec<'_> {
    /// 実行時に決まる分岐先 `target`。正準でなければ命令は完了しない。
    pub(super) fn checked(&mut self, target: Value) -> Value {
        // 2^47 を足すと、正準の番地はちょうど 0 から 2^48 - 1 になる。
        let moved = self.b.bin_c(Bin::Add, target, 1 << 47);
        let when = self.b.bin_c(Bin::Shr, moved, 48);
        self.b.effect(Effect::Leave { when });
        target
    }

    /// 分岐・呼び出し・復帰を持ち上げ、次の命令の番地を返す。
    pub(super) fn branch(&mut self, op: Op) -> Option<Value> {
        match op {
            Op::Branch(Branch::Jmp { target }) => self.target(target),
            Op::Branch(Branch::Call { target }) => {
                let target = self.target(target)?;
                let back = self.b.c(self.rip);
                self.push(Width::W64, back);
                Some(target)
            }
            Op::Branch(Branch::Jcc { cond, target }) => {
                let to = self.target(Target::Direct(target))?;
                let holds = self.flags.cond(self.b, cond);
                let fall = self.b.c(self.rip);
                Some(self.b.select(holds, to, fall))
            }
            Op::Branch(Branch::Loop { kind, target, addr }) => {
                let to = self.target(Target::Direct(target))?;
                let taken = self.loop_taken(kind, addr);
                let fall = self.b.c(self.rip);
                Some(self.b.select(taken, to, fall))
            }
            Op::Branch(Branch::Ret { pop }) => {
                let target = self.pop(Width::W64);
                let target = self.checked(target);
                let above = self.next.get(Reg::Rsp);
                let above = self.b.bin_c(Bin::Add, above, u64::from(pop));
                self.next.set(Reg::Rsp, above);
                Some(target)
            }
            Op::Alu { .. }
            | Op::Test { .. }
            | Op::Mov { .. }
            | Op::MovExtend { .. }
            | Op::Lea { .. }
            | Op::Xchg { .. }
            | Op::Unary { .. }
            | Op::MulDiv { .. }
            | Op::Imul { .. }
            | Op::Shift { .. }
            | Op::DoubleShift { .. }
            | Op::Bit { .. }
            | Op::BitScan { .. }
            | Op::Bits(..)
            | Op::Bswap { .. }
            | Op::Xadd { .. }
            | Op::Cmpxchg { .. }
            | Op::CmpxchgPair { .. }
            | Op::Setcc { .. }
            | Op::Cmov { .. }
            | Op::Stack(Stack::Push { .. } | Stack::Pop { .. } | Stack::Pushf { .. } | Stack::Popf { .. } | Stack::Leave { .. } | Stack::Enter { .. } | Stack::PushSelector { .. } | Stack::PopSelector { .. })
            | Op::Selector(_)
            | Op::System(_)
            | Op::Far(_)
            | Op::Lahf
            | Op::Sahf
            | Op::Flag(_)
            | Op::Extend { .. }
            | Op::SignSplit { .. }
            | Op::Xlat { .. }
            | Op::Str { .. }
            | Op::Nop
            | Op::X87 { .. }
            | Op::Mmx { .. }
            | Op::Avx(_)
            | Op::Sse(_)
            | Op::Trap(_)
            | Op::Syscall
            | Op::Cpuid
            | Op::Rdtsc => None,
        }
    }

    /// 分岐先の番地。間接の分岐先は、正準でなければ命令を完了しない作用を足す。
    pub(super) fn target(&mut self, target: Target) -> Option<Value> {
        match target {
            Target::Direct(addr) => canonical(addr).then(|| self.b.c(addr)),
            Target::Indirect(place) => {
                let target = self.read(Width::W64, place);
                Some(self.checked(target))
            }
        }
    }

    /// LOOP・LOOPcc・JRCXZ が分岐するか (0 か 1)。LOOP は RCX (番地の幅) を減らす。
    pub(super) fn loop_taken(&mut self, kind: LoopKind, addr: AddrSize) -> Value {
        let (counter, width) = (RegRef::Low(Reg::Rcx), addr.width());
        let count = self.part(width, counter);
        if kind == LoopKind::Jecxz {
            return self.b.bin_c(Bin::Eq, count, 0);
        }
        let left = self.b.bin_c(Bin::Sub, count, 1);
        let left = self.wrap(left, addr);
        self.set_part(width, counter, left);
        self.flags.loops(self.b, kind, left)
    }
}

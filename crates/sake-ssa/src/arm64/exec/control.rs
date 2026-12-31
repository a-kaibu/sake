//! 分岐、戻り先、システムの命令。

use sake_arm64::exec::{LINE, fixed};
use sake_arm64::fp::{Control, Status};
use sake_arm64::inst::{Branch, JumpKind, MemSize, System, SystemRegister, WritableRegister};
use sake_arm64::{Gpr, Index, Size};
use crate::ir::{Bin, Value};
use crate::arm64::{Data, Effect};
use super::{ArmExec};

impl ArmExec<'_> {
    /// 分岐を持ち上げ、次の命令の番地を返す。
    pub(super) fn branch(&mut self, inst: Branch) -> Value {
        let next = self.pc.wrapping_add(4);
        // 条件の値 (0 でなければ飛ぶか、0 なら飛ぶか) と飛び先。
        let (test, nonzero, offset) = match inst {
            Branch::Always { link, offset } => {
                self.link(link);
                return self.b.c(self.pc.wrapping_add(offset));
            }
            Branch::Register { kind, rn } => {
                let target = self.reg(rn);
                self.link(kind == JumpKind::Call);
                return target;
            }
            Branch::If { cond, offset } => (self.now.flags.holds(self.b, cond), true, offset),
            Branch::Compare { nonzero, size, rt, offset } => (self.part(size, rt), nonzero, offset),
            Branch::Test { nonzero, rt, bit, offset } => {
                let value = self.reg(rt);
                (self.b.bit(value, bit), nonzero, offset)
            }
        };
        let (target, next) = (self.b.c(self.pc.wrapping_add(offset)), self.b.c(next));
        let (then, otherwise) = if nonzero { (target, next) } else { (next, target) };
        self.b.select(test, then, otherwise)
    }

    /// 戻り先を X30 に書く。
    pub(super) fn link(&mut self, link: bool) {
        if link {
            let back = self.b.c(self.pc.wrapping_add(4));
            self.set(Gpr::X(Index::LR), Size::X, back);
        }
    }

    /// システムの命令。
    pub(super) fn system(&mut self, inst: System) -> Option<()> {
        match inst {
            System::Hint(_) | System::Barrier(_) => {}
            System::ClearExclusive => self.release(),
            System::Read { rt, reg } => {
                let value = match (reg, fixed(reg)) {
                    (_, Some(value)) => self.b.c(value),
                    (SystemRegister::Nzcv, None) => self.now.flags.value,
                    (SystemRegister::Tpidr, None) => self.now.tpidr,
                    (SystemRegister::TpidrRo, None) => self.now.tpidrro,
                    (SystemRegister::FloatControl, None) => self.now.control,
                    (SystemRegister::FloatStatus, None) => self.now.status,
                    (
                        SystemRegister::Counter
                        | SystemRegister::CacheType
                        | SystemRegister::ZeroBlock
                        | SystemRegister::CounterFrequency,
                        None,
                    ) => return None,
                };
                self.set(rt, Size::X, value);
            }
            System::Write { rt, reg } => {
                let value = self.reg(rt);
                match reg {
                    WritableRegister::Nzcv => self.now.flags.write(self.b, value),
                    WritableRegister::Tpidr => self.now.tpidr = value,
                    WritableRegister::FloatStatus => {
                        self.now.status = self.b.bin_c(Bin::And, value, Status::from_register(u64::MAX).register());
                        self.settled.steady = false;
                    }
                    WritableRegister::FloatControl => {
                        self.now.control = self.b.bin_c(Bin::And, value, Control::from_register(u64::MAX).register());
                        // 後の浮動小数点の命令は、書いた値を確かめ直す。
                        self.settled.plain = false;
                        self.settled.steady = false;
                    }
                }
            }
            System::DataCache { op: _, rt } => {
                let addr = self.reg(rt);
                self.b.effect(Effect::Load { size: MemSize::B1, addr });
            }
            System::ZeroBlock(rt) => {
                let at = self.reg(rt);
                let addr = self.b.bin_c(Bin::And, at, !(LINE - 1));
                self.store(addr, Data::Zeros);
            }
            System::InvalidateCode(_) => return None,
        }
        Some(())
    }
}

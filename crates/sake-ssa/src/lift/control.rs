//! 分岐と、フラグ・累算器・バイトの並びの命令の持ち上げ。

use sake_cpu::inst::{FlagOp, LoopKind, Op, Target};
use sake_cpu::{Flags, Reg, RegRef, Width};

use super::{AH, Exec, LAHF, Lifter, PAGE_BITS, accumulator};
use crate::alias::stored;
use crate::ir::{Bin, Node, Value};

impl Lifter {
    /// 最後の命令 (分岐) の行き先を続けて持ち上げてよいなら、その行き先。行き先が定数か、同じ番地・
    /// 同じ幅の前の書き込みが書いた定数を読んだ値で、`start` と同じ頁にあり、`start` でも
    /// `visited` のアドレスでもないとき。
    pub(super) fn follow(&self, start: u32, visited: &[u32]) -> Option<u32> {
        let eip = self.steps.last()?.after.eip;
        let constant = |value: Value| match self.b.nodes.get(value.index()).copied() {
            Some(Node::Const(k)) => Some(k),
            Some(Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Select(..)) | None => None,
        };
        let target = match self.b.nodes.get(eip.index()).copied()? {
            Node::Const(k) => k,
            Node::Load(k) => constant(stored(&self.b.nodes, &self.b.effects, usize::try_from(k).ok()?)?)?,
            Node::Input(_) | Node::Bin(..) | Node::Select(..) => return None,
        };
        let same_page = target >> PAGE_BITS == start >> PAGE_BITS;
        (same_page && target != start && !visited.contains(&target)).then_some(target)
    }
}

impl Exec<'_> {
    /// フラグ・累算器・バイトの並びの命令。持ち上げない命令なら `false`。
    pub(super) fn register_ops(&mut self, op: Op) -> bool {
        match op {
            Op::Lahf => {
                let low = self.b.bin_c(Bin::And, self.old.flags, LAHF);
                let low = self.b.bin_c(Bin::Or, low, 2);
                self.set_part(AH, low);
            }
            Op::Sahf => {
                let ah = self.old_part(AH);
                self.next.flags = self.b.with(self.old.flags, LAHF, ah);
            }
            Op::Flag(op) => {
                let flags = self.old.flags;
                self.next.flags = match op {
                    FlagOp::Clc => self.b.bin_c(Bin::And, flags, !Flags::CF),
                    FlagOp::Stc => self.b.bin_c(Bin::Or, flags, Flags::CF),
                    FlagOp::Cmc => self.b.bin_c(Bin::Xor, flags, Flags::CF),
                    FlagOp::Cld => self.b.bin_c(Bin::And, flags, !Flags::DF),
                    FlagOp::Std => self.b.bin_c(Bin::Or, flags, Flags::DF),
                };
            }
            Op::Extend { narrow } => {
                let (from, to) = if narrow { (Width::W8, Width::W16) } else { (Width::W16, Width::W32) };
                let low = self.old_part(accumulator(from));
                let value = self.b.sign_extend(from, low);
                self.set_part(accumulator(to), value);
            }
            Op::SignSplit { narrow } => {
                let width = if narrow { Width::W16 } else { Width::W32 };
                let acc = self.old_part(accumulator(width));
                let negative = self.b.msb(width, acc);
                let zero = self.b.c(0);
                let fill = self.b.bin(Bin::Sub, zero, negative);
                let fill = self.b.bin_c(Bin::And, fill, width.mask());
                self.set_part(RegRef::low(width, Reg::Edx), fill);
            }
            Op::Xlat { seg } => {
                let al = self.old_part(accumulator(Width::W8));
                let offset = self.b.bin(Bin::Add, self.old.get(Reg::Ebx), al);
                let base = self.segment(seg);
                let addr = self.b.bin(Bin::Add, base, offset);
                let value = self.b.load(Width::W8, addr);
                self.set_part(accumulator(Width::W8), value);
            }
            Op::Bswap { reg } => {
                let x = self.old.get(reg);
                let top = self.b.bin_c(Bin::Shl, x, 24);
                let up = self.b.bin_c(Bin::Shl, x, 8);
                let up = self.b.bin_c(Bin::And, up, 0x00FF_0000);
                let down = self.b.bin_c(Bin::Shr, x, 8);
                let down = self.b.bin_c(Bin::And, down, 0x0000_FF00);
                let bottom = self.b.bin_c(Bin::Shr, x, 24);
                let high = self.b.bin(Bin::Or, top, up);
                let low = self.b.bin(Bin::Or, down, bottom);
                let swapped = self.b.bin(Bin::Or, high, low);
                self.set_reg(reg, swapped);
            }
            Op::Nop => {}
            // 掛け算・割り算 (32 ビットの演算の外)、つないだシフト、ビット検査、交換して加算・
            // 比較して交換、8 つのレジスタ・EFLAGS の積み下ろし (TF を変えうる)、文字列命令、例外は
            // 持ち上げない。body が扱う命令はここへ来ない。
            Op::Alu { .. }
            | Op::Test { .. }
            | Op::Mov { .. }
            | Op::MovExtend { .. }
            | Op::Lea { .. }
            | Op::Xchg { .. }
            | Op::Unary { .. }
            | Op::Shift { .. }
            | Op::Setcc { .. }
            | Op::Cmov { .. }
            | Op::Push { .. }
            | Op::Pop { .. }
            | Op::Leave
            | Op::MulDiv { .. }
            | Op::Imul { .. }
            | Op::DoubleShift { .. }
            | Op::Bit { .. }
            | Op::BitScan { .. }
            | Op::Xadd { .. }
            | Op::Cmpxchg { .. }
            | Op::Pushad
            | Op::Popad
            | Op::Pushfd
            | Op::Popfd
            | Op::Str { .. }
            | Op::Trap(_)
            | Op::Into
            | Op::Call { .. }
            | Op::Jmp { .. }
            | Op::Jcc { .. }
            | Op::Loop { .. }
            | Op::Ret { .. } => return false,
        }
        true
    }

    fn target(&mut self, target: Target) -> Value {
        match target {
            Target::Direct(addr) => self.b.c(addr),
            Target::Indirect(place) => self.read(Width::W32, place),
        }
    }

    /// 分岐の命令。次の命令のアドレスを返す。分岐でなければ `None`。
    pub(super) fn branch(&mut self, op: Op, next: u32) -> Option<Value> {
        Some(match op {
            Op::Jmp { target } => self.target(target),
            Op::Jcc { cond, target } => {
                let holds = self.cond(cond);
                let taken = self.b.c(target);
                let fall = self.b.c(next);
                self.b.select(holds, taken, fall)
            }
            Op::Call { target } => {
                let target = self.target(target);
                let back = self.b.c(next);
                self.push(back);
                target
            }
            Op::Ret { pop } => {
                let eip = self.pop();
                let esp = self.b.bin_c(Bin::Add, self.next.get(Reg::Esp), u32::from(pop));
                self.set_reg(Reg::Esp, esp);
                eip
            }
            Op::Loop { kind, target } => {
                let taken = self.loop_taken(kind);
                let to = self.b.c(target);
                let fall = self.b.c(next);
                self.b.select(taken, to, fall)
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
            | Op::Bswap { .. }
            | Op::Xadd { .. }
            | Op::Cmpxchg { .. }
            | Op::Setcc { .. }
            | Op::Cmov { .. }
            | Op::Push { .. }
            | Op::Pop { .. }
            | Op::Pushad
            | Op::Popad
            | Op::Pushfd
            | Op::Popfd
            | Op::Lahf
            | Op::Sahf
            | Op::Flag(_)
            | Op::Extend { .. }
            | Op::SignSplit { .. }
            | Op::Xlat { .. }
            | Op::Leave
            | Op::Str { .. }
            | Op::Nop
            | Op::Trap(_)
            | Op::Into => return None,
        })
    }

    fn loop_taken(&mut self, kind: LoopKind) -> Value {
        let ecx = self.old.get(Reg::Ecx);
        let zero = self.b.c(0);
        if kind == LoopKind::Jecxz {
            return self.b.bin(Bin::Eq, ecx, zero);
        }
        let ecx = self.b.bin_c(Bin::Sub, ecx, 1);
        self.set_reg(Reg::Ecx, ecx);
        let ended = self.b.bin(Bin::Eq, ecx, zero);
        let more = self.b.not1(ended);
        let zf = self.b.flag(self.old.flags, Flags::ZF);
        match kind {
            LoopKind::Loope => self.b.bin(Bin::And, more, zf),
            LoopKind::Loopne => {
                let clear = self.b.not1(zf);
                self.b.bin(Bin::And, more, clear)
            }
            LoopKind::Loop | LoopKind::Jecxz => more,
        }
    }
}

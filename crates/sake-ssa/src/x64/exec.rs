//! 一つの命令の持ち上げ。参照実行器 (sake-x64 の `exec`) の `Ctx::execute` と同じ順に写す: 読み出しは命令の前の状態
//! (`old`) から、書き込みは命令の後の状態 (`next`) へ、メモリへの書き込みは命令の最後に一つだけ。

use sake_cpu::Flags;
use sake_cpu::alu::Cond;
use sake_x64::inst::{AddrSize, Branch, Op, Place, Seg, Stack};
use sake_x64::{Bank, ByteHigh, Reg, RegRef, Width};

use crate::build::Builder;
use crate::exact::Settled;
use crate::flags::Status;
use crate::ir::{Bin, Value, V128};

use super::{Effect, X64};

mod access;
mod control;

pub(super) const ACC: RegRef = RegRef::Low(Reg::Rax);
pub(super) const DATA: RegRef = RegRef::Low(Reg::Rdx);
pub(super) const AH: RegRef = RegRef::High(ByteHigh::Ah);

/// 一つの命令の途中。
pub(super) struct Exec<'a> {
    pub(super) b: &'a mut Builder<X64>,
    pub(super) old: Bank<Value>,
    pub(super) next: Bank<Value>,
    pub(super) fs: Value,
    pub(super) gs: Value,
    /// MXCSR。
    pub(super) mxcsr: Value,
    /// 命令の後の XMM (書くまでは命令の前の値)。
    pub(super) xmm: [V128; 16],
    /// 浮動小数点の、ブロックの中で確かめた事。
    pub(super) settled: &'a mut Settled,
    /// 次の命令の番地。
    pub(super) rip: u64,
    /// 命令の最後に行う書き込み。
    pub(super) store: Option<Effect>,
    /// RFLAGS。
    pub(super) flags: Status<Width>,
}

impl Exec<'_> {
    /// 命令を持ち上げ、次の命令の番地を返す。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令なら `None` (足した値と作用は呼ぶ側が捨てる)
    /// - 後: 命令の作用と命令の後の状態を参照実行器と同じ意味で作り、次の命令の番地 @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn execute(&mut self, op: Op) -> Option<Value> {
        match op {
            Op::Alu { op, width, dst, src } => self.alu(op, width, dst, src),
            Op::Test { width, a, b } => {
                let a = self.read(width, a);
                let b = self.operand(width, b);
                self.flags.logic(self.b, Bin::And, width, a, b);
            }
            Op::Mov { width, dst, src } => {
                let value = self.operand(width, src);
                self.write(width, dst, value);
            }
            Op::MovExtend { sign, width, from, dst, src } => {
                let value = self.read(from, src);
                let value = if sign.is_signed() { self.b.sign_extend(from, value) } else { value };
                self.set_part(width, RegRef::Low(dst), value);
            }
            Op::Lea { width, dst, mem } => {
                let offset = self.offset(self.old, mem);
                self.set_part(width, RegRef::Low(dst), offset);
            }
            Op::Xchg { width, a, b } => {
                let value = self.read(width, a);
                let other = self.part(width, b);
                self.set_part(width, b, value);
                self.write(width, a, other);
            }
            Op::Unary { op, width, dst } => {
                let a = self.read(width, dst);
                let result = self.flags.unary(self.b, op, width, a);
                self.write(width, dst, result);
            }
            Op::MulDiv { op, width, src } => self.mul_div(op, width, src),
            Op::Imul { width, dst, a, b } => self.imul(width, dst, a, b),
            Op::Shift { op, width, dst, count } => {
                if !self.shift_or_rotate(op, width, dst, count) {
                    return None;
                }
            }
            Op::DoubleShift { left, width: width @ (Width::W32 | Width::W64), dst, src, count } => self.double_shift(left, width, dst, src, count),
            Op::Bit { op, width, base, index } => self.bit(op, width, base, index),
            Op::BitScan { reverse, width, dst, src } => self.bit_scan(reverse, width, dst, src),
            Op::Bswap { width, reg } => self.bswap(width, reg),
            Op::Xadd { width, dst, src } => self.xadd(width, dst, src),
            Op::Cmpxchg { width, dst, src } => self.cmpxchg(width, dst, src),
            Op::Setcc { cond, dst } => {
                let value = self.flags.cond(self.b, cond);
                self.write(Width::W8, dst, value);
            }
            Op::Cmov { cond, width, dst, src } => self.cmov(cond, width, dst, src),
            Op::Stack(Stack::Push { width, src }) => {
                let value = self.operand(width, src);
                self.push(width, value);
            }
            Op::Stack(Stack::Pop { width, dst }) => self.pop_to(width, dst),
            Op::Lahf => {
                let low = self.flags.low_byte(self.b);
                self.set_part(Width::W8, AH, low);
            }
            Op::Sahf => {
                let ah = self.part(Width::W8, AH);
                self.flags.set(self.b, Flags::LAHF, ah);
            }
            Op::Flag(op) => self.flags.flag_op(self.b, op),
            Op::Extend { width } => self.extend(width),
            Op::SignSplit { width } => {
                let up = self.b.sign_extend(width, self.old.get(Reg::Rax));
                let fill = self.b.bin_c(Bin::Sar, up, 63);
                self.set_part(width, DATA, fill);
            }
            Op::Xlat { seg, addr } => self.xlat(seg, addr),
            Op::Stack(Stack::Leave { width }) => {
                let frame = self.old.get(Reg::Rbp);
                self.next.set(Reg::Rsp, frame);
                let rbp = self.pop(width);
                self.set_part(width, RegRef::Low(Reg::Rbp), rbp);
            }
            Op::Sse(op) => {
                if !self.sse(op) {
                    return None;
                }
            }
            Op::Nop => {}
            Op::Branch(Branch::Call { .. } | Branch::Jmp { .. } | Branch::Jcc { .. } | Branch::Loop { .. } | Branch::Ret { .. }) => return self.branch(op),
            Op::DoubleShift { .. }
            | Op::Bits(..)
            | Op::CmpxchgPair { .. }
            | Op::Stack(Stack::Pushf { .. } | Stack::Popf { .. } | Stack::Enter { .. } | Stack::PushSelector { .. } | Stack::PopSelector { .. })
            | Op::Selector(_)
            | Op::System(_)
            | Op::Far(_)
            | Op::Str { .. }
            | Op::X87 { .. }
            | Op::Mmx { .. }
            | Op::Avx(_)
            | Op::Trap(_)
            | Op::Syscall
            | Op::Cpuid
            | Op::Rdtsc => return None,
        }
        Some(self.b.c(self.rip))
    }

    /// CMOVcc。32 ビットの形は、条件が成り立たなくても上のビットを 0 にする。
    fn cmov(&mut self, cond: Cond, width: Width, dst: Reg, src: Place) {
        let dst = RegRef::Low(dst);
        let value = self.read(width, src);
        let kept = self.part(width, dst);
        let holds = self.flags.cond(self.b, cond);
        let chosen = self.b.select(holds, value, kept);
        self.set_part(width, dst, chosen);
    }

    /// POP。メモリの宛先の番地は、RSP を進めた後の値で計算する。
    fn pop_to(&mut self, width: Width, dst: Place) {
        let value = self.pop(width);
        match dst {
            Place::Reg(reg) => self.set_part(width, reg, value),
            Place::Mem(mem) => self.stage(self.next, width, mem, value),
        }
    }

    /// CBW・CWDE・CDQE。
    fn extend(&mut self, width: Width) {
        let half = match width {
            Width::W8 | Width::W16 => Width::W8,
            Width::W32 => Width::W16,
            Width::W64 => Width::W32,
        };
        let value = self.b.sign_extend(half, self.old.get(Reg::Rax));
        self.set_part(width, ACC, value);
    }

    /// XLAT。
    fn xlat(&mut self, seg: Seg, addr: AddrSize) {
        let al = self.part(Width::W8, ACC);
        let offset = self.b.bin(Bin::Add, self.old.get(Reg::Rbx), al);
        let offset = self.wrap(offset, addr);
        let addr = self.linear(seg, offset);
        let value = self.load(Width::W8, addr);
        self.set_part(Width::W8, ACC, value);
    }
}

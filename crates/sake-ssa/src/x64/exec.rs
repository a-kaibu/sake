//! 一つの命令の持ち上げ。参照実行器 (sake-x64 の `exec`) の `Ctx::execute` と同じ順に写す: 読み出しは命令の前の状態
//! (`old`) から、書き込みは命令の後の状態 (`next`) へ、メモリへの書き込みは命令の最後に一つだけ。

use sake_cpu::Flags;
use sake_cpu::alu::Cond;
use sake_x64::inst::{AddrSize, Base, LoopKind, MemRef, Op, Place, Seg, Target, Value as Operand};
use sake_x64::{Bank, ByteHigh, Reg, RegRef, Width, canonical};

use crate::build::Builder;
use crate::exact::Settled;
use crate::flags::Status;
use crate::ir::{Bin, Value, V128};

use super::{Effect, X64};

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
    /// レジスタの値 `whole` の部分 (上は 0)。
    ///
    /// # 契約
    /// - 後: Cpu::part と同じ部分
    /// - 変える: self.b
    fn part_of(&mut self, whole: Value, width: Width, reg: RegRef) -> Value {
        match (reg, width) {
            (RegRef::Low(_), Width::W64) => whole,
            (RegRef::Low(_), Width::W8 | Width::W16 | Width::W32) => self.b.bin_c(Bin::And, whole, width.mask()),
            (RegRef::High(_), _) => {
                let down = self.b.bin_c(Bin::Shr, whole, 8);
                self.b.bin_c(Bin::And, down, 0xFF)
            }
        }
    }

    /// 命令の前のレジスタの部分。
    ///
    /// # 契約
    /// - 後: Cpu::part と同じ部分
    /// - 変える: self.b
    pub(super) fn part(&mut self, width: Width, reg: RegRef) -> Value {
        let whole = match reg {
            RegRef::Low(reg) => self.old.get(reg),
            RegRef::High(high) => self.old.get(high.owner()),
        };
        self.part_of(whole, width, reg)
    }

    /// 命令の後のレジスタの部分を `value` にする。
    ///
    /// # 契約
    /// - 後: Cpu::set_part と同じ (32 ビットの書き込みは上を 0 にし、8・16 ビットの書き込みは他のビットを保つ)
    /// - 変える: self.b, self.next
    pub(super) fn set_part(&mut self, width: Width, reg: RegRef, value: Value) {
        let owner = match reg {
            RegRef::Low(reg) => reg,
            RegRef::High(high) => high.owner(),
        };
        let whole = self.next.get(owner);
        let new = match (reg, width) {
            (RegRef::Low(_), Width::W64) => value,
            (RegRef::Low(_), Width::W32) => self.b.bin_c(Bin::And, value, width.mask()),
            (RegRef::Low(_), Width::W8 | Width::W16) => self.b.with(whole, width.mask(), value),
            (RegRef::High(_), _) => {
                let up = self.b.bin_c(Bin::Shl, value, 8);
                self.b.with(whole, 0xFF00, up)
            }
        };
        self.next.set(owner, new);
    }

    /// 実効アドレス (セグメントの基底を足す前)。
    ///
    /// # 契約
    /// - 後: 状態 `regs` での参照実行器の offset_of と同じ値
    /// - 変える: self.b
    pub(super) fn offset(&mut self, regs: Bank<Value>, mem: MemRef) -> Value {
        let mut sum = match mem.base {
            Base::Rip => self.b.c(self.rip.wrapping_add(mem.disp)),
            Base::None => self.b.c(mem.disp),
            Base::Reg(base) => self.b.bin_c(Bin::Add, regs.get(base), mem.disp),
        };
        if let Some((index, scale)) = mem.index {
            let scaled = self.b.bin_c(Bin::Shl, regs.get(index), u64::from(scale));
            sum = self.b.bin(Bin::Add, sum, scaled);
        }
        self.wrap(sum, mem.addr)
    }

    /// 番地の幅に切る。
    ///
    /// # 契約
    /// - 後: `value` を番地の幅 `addr` に切った値
    /// - 変える: self.b
    pub(super) fn wrap(&mut self, value: Value, addr: AddrSize) -> Value {
        match addr {
            AddrSize::A64 => value,
            AddrSize::A32 => self.b.bin_c(Bin::And, value, Width::W32.mask()),
        }
    }

    /// セグメント `seg` の基底を足した番地。
    ///
    /// # 契約
    /// - 後: `offset` に `seg` の基底を足した値
    /// - 変える: self.b
    pub(super) fn linear(&mut self, seg: Seg, offset: Value) -> Value {
        let base = match seg {
            Seg::Flat => return offset,
            Seg::Fs => self.fs,
            Seg::Gs => self.gs,
        };
        self.b.bin(Bin::Add, base, offset)
    }

    /// 状態 `regs` でのメモリのオペランドの番地。
    ///
    /// # 契約
    /// - 後: 参照実行器の linear と同じ値
    /// - 変える: self.b
    pub(super) fn address(&mut self, regs: Bank<Value>, mem: MemRef) -> Value {
        let offset = self.offset(regs, mem);
        self.linear(mem.seg, offset)
    }

    /// # 契約
    /// - 後: `addr` から幅 `width` を読む作用を足し、読んだ値 (上は 0)
    /// - 変える: self.b
    pub(super) fn load(&mut self, width: Width, addr: Value) -> Value {
        self.b.yielding(Effect::Load { width, addr })
    }

    /// # 契約
    /// - 後: 命令の前の `place` の値 (上は 0)
    /// - 変える: self.b
    pub(super) fn read(&mut self, width: Width, place: Place) -> Value {
        match place {
            Place::Reg(reg) => self.part(width, reg),
            Place::Mem(mem) => {
                let addr = self.address(self.old, mem);
                self.load(width, addr)
            }
        }
    }

    /// # 契約
    /// - 後: オペランドの値 (上は 0)
    /// - 変える: self.b
    pub(super) fn operand(&mut self, width: Width, operand: Operand) -> Value {
        match operand {
            Operand::Place(place) => self.read(width, place),
            Operand::Imm(imm) => self.b.c(imm & width.mask()),
        }
    }

    /// # 契約
    /// - 後: 状態 `regs` での `mem` の番地へ `value` の下の `width` を書く作用を、命令の最後に置く
    /// - 変える: self.b, self.store
    fn stage(&mut self, regs: Bank<Value>, width: Width, mem: MemRef, value: Value) {
        let addr = self.address(regs, mem);
        self.store = Some(Effect::Store { width, addr, value });
    }

    /// # 契約
    /// - 後: `place` へ `value` の下の `width` を書く (メモリなら命令の最後の作用として置く)
    /// - 変える: self.b, self.next, self.store
    pub(super) fn write(&mut self, width: Width, place: Place, value: Value) {
        match place {
            Place::Reg(reg) => self.set_part(width, reg, value),
            Place::Mem(mem) => self.stage(self.old, width, mem, value),
        }
    }

    /// # 契約
    /// - 後: RSP を幅だけ下げ、そこへ `value` を書く作用を命令の最後に置く
    /// - 変える: self.b, self.next, self.store
    fn push(&mut self, width: Width, value: Value) {
        let addr = self.b.bin_c(Bin::Sub, self.next.get(Reg::Rsp), u64::from(width.bytes()));
        self.next.set(Reg::Rsp, addr);
        self.store = Some(Effect::Store { width, addr, value });
    }

    /// # 契約
    /// - 後: RSP から幅だけ読んだ値。RSP を幅だけ上げる
    /// - 変える: self.b, self.next
    fn pop(&mut self, width: Width) -> Value {
        let rsp = self.next.get(Reg::Rsp);
        let value = self.load(width, rsp);
        let above = self.b.bin_c(Bin::Add, rsp, u64::from(width.bytes()));
        self.next.set(Reg::Rsp, above);
        value
    }

    /// 実行時に決まる分岐先 `target`。正準でなければ命令は完了しない。
    ///
    /// # 契約
    /// - 後: `target` が正準でなければ完了しない作用を足し、`target` を返す
    /// - 変える: self.b
    fn checked(&mut self, target: Value) -> Value {
        // 2^47 を足すと、正準の番地はちょうど 0 から 2^48 - 1 になる。
        let moved = self.b.bin_c(Bin::Add, target, 1 << 47);
        let when = self.b.bin_c(Bin::Shr, moved, 48);
        self.b.effect(Effect::Leave { when });
        target
    }

    /// 命令を持ち上げ、次の命令の番地を返す。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令なら `None` (足した値と作用は呼ぶ側が捨てる)
    /// - 後: 命令の作用と命令の後の状態を参照実行器と同じ意味で作り、次の命令の番地 @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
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
            Op::MovExtend { signed, width, from, dst, src } => {
                let value = self.read(from, src);
                let value = if signed { self.b.sign_extend(from, value) } else { value };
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
            Op::Push { width, src } => {
                let value = self.operand(width, src);
                self.push(width, value);
            }
            Op::Pop { width, dst } => self.pop_to(width, dst),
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
            Op::Leave { width } => {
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
            Op::Call { .. } | Op::Jmp { .. } | Op::Jcc { .. } | Op::Loop { .. } | Op::Ret { .. } => return self.branch(op),
            Op::DoubleShift { .. }
            | Op::Popcnt { .. }
            | Op::CmpxchgPair { .. }
            | Op::Pushf { .. }
            | Op::Popf { .. }
            | Op::Str { .. }
            | Op::X87 { .. }
            | Op::Mmx { .. }
            | Op::Trap(_)
            | Op::Syscall
            | Op::Cpuid
            | Op::Rdtsc => return None,
        }
        Some(self.b.c(self.rip))
    }

    /// 分岐・呼び出し・復帰を持ち上げ、次の命令の番地を返す。
    ///
    /// # 契約
    /// - 拒む: 分岐でない命令か、直接の分岐先が正準でなければ `None` (参照実行器が例外にする)
    /// - 後: 命令の作用と命令の後の状態を作り、次の命令の番地
    /// - 変える: self
    fn branch(&mut self, op: Op) -> Option<Value> {
        match op {
            Op::Jmp { target } => self.target(target),
            Op::Call { target } => {
                let target = self.target(target)?;
                let back = self.b.c(self.rip);
                self.push(Width::W64, back);
                Some(target)
            }
            Op::Jcc { cond, target } => {
                let to = self.target(Target::Direct(target))?;
                let holds = self.flags.cond(self.b, cond);
                let fall = self.b.c(self.rip);
                Some(self.b.select(holds, to, fall))
            }
            Op::Loop { kind, target, addr } => {
                let to = self.target(Target::Direct(target))?;
                let taken = self.loop_taken(kind, addr);
                let fall = self.b.c(self.rip);
                Some(self.b.select(taken, to, fall))
            }
            Op::Ret { pop } => {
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
            | Op::Popcnt { .. }
            | Op::Bswap { .. }
            | Op::Xadd { .. }
            | Op::Cmpxchg { .. }
            | Op::CmpxchgPair { .. }
            | Op::Setcc { .. }
            | Op::Cmov { .. }
            | Op::Push { .. }
            | Op::Pop { .. }
            | Op::Pushf { .. }
            | Op::Popf { .. }
            | Op::Lahf
            | Op::Sahf
            | Op::Flag(_)
            | Op::Extend { .. }
            | Op::SignSplit { .. }
            | Op::Xlat { .. }
            | Op::Leave { .. }
            | Op::Str { .. }
            | Op::Nop
            | Op::X87 { .. }
            | Op::Mmx { .. }
            | Op::Sse(_)
            | Op::Trap(_)
            | Op::Syscall
            | Op::Cpuid
            | Op::Rdtsc => None,
        }
    }

    /// # 契約
    /// - 拒む: 直接の分岐先が正準でなければ `None`
    /// - 後: 分岐先の番地。間接の分岐先は、正準でなければ命令を完了しない作用を足す
    /// - 変える: self.b
    fn target(&mut self, target: Target) -> Option<Value> {
        match target {
            Target::Direct(addr) => canonical(addr).then(|| self.b.c(addr)),
            Target::Indirect(place) => {
                let target = self.read(Width::W64, place);
                Some(self.checked(target))
            }
        }
    }

    /// LOOP・LOOPcc・JRCXZ が分岐するか (0 か 1)。LOOP は RCX (番地の幅) を減らす。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ条件 (0 か 1)
    /// - 変える: self.b, self.next
    fn loop_taken(&mut self, kind: LoopKind, addr: AddrSize) -> Value {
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

    /// CMOVcc。32 ビットの形は、条件が成り立たなくても上のビットを 0 にする。
    ///
    /// # 契約
    /// - 後: 参照実行器の Op::Cmov と同じ
    /// - 変える: self
    fn cmov(&mut self, cond: Cond, width: Width, dst: Reg, src: Place) {
        let dst = RegRef::Low(dst);
        let value = self.read(width, src);
        let kept = self.part(width, dst);
        let holds = self.flags.cond(self.b, cond);
        let chosen = self.b.select(holds, value, kept);
        self.set_part(width, dst, chosen);
    }

    /// POP。メモリの宛先の番地は、RSP を進めた後の値で計算する。
    ///
    /// # 契約
    /// - 後: 参照実行器の Op::Pop と同じ
    /// - 変える: self
    fn pop_to(&mut self, width: Width, dst: Place) {
        let value = self.pop(width);
        match dst {
            Place::Reg(reg) => self.set_part(width, reg, value),
            Place::Mem(mem) => self.stage(self.next, width, mem, value),
        }
    }

    /// CBW・CWDE・CDQE。
    ///
    /// # 契約
    /// - 後: 累算器の下の半分を符号で広げる
    /// - 変える: self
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
    ///
    /// # 契約
    /// - 後: 参照実行器の Op::Xlat と同じ
    /// - 変える: self
    fn xlat(&mut self, seg: Seg, addr: AddrSize) {
        let al = self.part(Width::W8, ACC);
        let offset = self.b.bin(Bin::Add, self.old.get(Reg::Rbx), al);
        let offset = self.wrap(offset, addr);
        let addr = self.linear(seg, offset);
        let value = self.load(Width::W8, addr);
        self.set_part(Width::W8, ACC, value);
    }
}

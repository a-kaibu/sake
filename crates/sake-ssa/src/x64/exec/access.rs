//! レジスタの部分、番地の計算、メモリとオペランドの読み書き。

use sake_x64::inst::{AddrSize, Base, MemRef, Place, Seg, Value as Operand};
use sake_x64::{Bank, Reg, RegRef, Width};
use crate::ir::{Bin, Value};
use crate::x64::Effect;
use super::{Exec};

impl Exec<'_> {
    /// レジスタの値 `whole` の部分 (上は 0)。
    pub(super) fn part_of(&mut self, whole: Value, width: Width, reg: RegRef) -> Value {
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
    pub(in crate::x64) fn part(&mut self, width: Width, reg: RegRef) -> Value {
        let whole = match reg {
            RegRef::Low(reg) => self.old.get(reg),
            RegRef::High(high) => self.old.get(high.owner()),
        };
        self.part_of(whole, width, reg)
    }

    /// 命令の後のレジスタの部分を `value` にする。
    pub(in crate::x64) fn set_part(&mut self, width: Width, reg: RegRef, value: Value) {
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
    pub(in crate::x64) fn offset(&mut self, regs: Bank<Value>, mem: MemRef) -> Value {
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
    pub(in crate::x64) fn wrap(&mut self, value: Value, addr: AddrSize) -> Value {
        match addr {
            AddrSize::A64 => value,
            AddrSize::A32 => self.b.bin_c(Bin::And, value, Width::W32.mask()),
        }
    }

    /// セグメント `seg` の基底を足した番地。
    pub(in crate::x64) fn linear(&mut self, seg: Seg, offset: Value) -> Value {
        let base = match seg {
            Seg::Flat => return offset,
            Seg::Fs => self.fs,
            Seg::Gs => self.gs,
        };
        self.b.bin(Bin::Add, base, offset)
    }

    /// 状態 `regs` でのメモリのオペランドの番地。
    pub(in crate::x64) fn address(&mut self, regs: Bank<Value>, mem: MemRef) -> Value {
        let offset = self.offset(regs, mem);
        self.linear(mem.seg, offset)
    }

    /// `addr` から幅 `width` を読む作用を足し、読んだ値 (上は 0)。
    pub(in crate::x64) fn load(&mut self, width: Width, addr: Value) -> Value {
        self.b.yielding(Effect::Load { width, addr })
    }

    /// 命令の前の `place` の値 (上は 0)。
    pub(in crate::x64) fn read(&mut self, width: Width, place: Place) -> Value {
        match place {
            Place::Reg(reg) => self.part(width, reg),
            Place::Mem(mem) => {
                let addr = self.address(self.old, mem);
                self.load(width, addr)
            }
        }
    }

    /// オペランドの値 (上は 0)。
    pub(in crate::x64) fn operand(&mut self, width: Width, operand: Operand) -> Value {
        match operand {
            Operand::Place(place) => self.read(width, place),
            Operand::Imm(imm) => self.b.c(imm & width.mask()),
        }
    }

    /// 状態 `regs` での `mem` の番地へ `value` の下の `width` を書く作用を、命令の最後に置く。
    pub(super) fn stage(&mut self, regs: Bank<Value>, width: Width, mem: MemRef, value: Value) {
        let addr = self.address(regs, mem);
        self.store = Some(Effect::Store { width, addr, value });
    }

    /// `place` へ `value` の下の `width` を書く (メモリなら命令の最後の作用として置く)。
    pub(in crate::x64) fn write(&mut self, width: Width, place: Place, value: Value) {
        match place {
            Place::Reg(reg) => self.set_part(width, reg, value),
            Place::Mem(mem) => self.stage(self.old, width, mem, value),
        }
    }

    /// RSP を幅だけ下げ、そこへ `value` を書く作用を命令の最後に置く。
    pub(super) fn push(&mut self, width: Width, value: Value) {
        let addr = self.b.bin_c(Bin::Sub, self.next.get(Reg::Rsp), u64::from(width.bytes()));
        self.next.set(Reg::Rsp, addr);
        self.store = Some(Effect::Store { width, addr, value });
    }

    /// RSP から幅だけ読んだ値。RSP を幅だけ上げる。
    pub(super) fn pop(&mut self, width: Width) -> Value {
        let rsp = self.next.get(Reg::Rsp);
        let value = self.load(width, rsp);
        let above = self.b.bin_c(Bin::Add, rsp, u64::from(width.bytes()));
        self.next.set(Reg::Rsp, above);
        value
    }
}

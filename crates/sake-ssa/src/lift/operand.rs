//! オペランドの読み書き: レジスタの部分、番地の計算、スタック。

use sake_cpu::inst::{AddrSize, MemRef, Place, Seg, Value as Operand};
use sake_cpu::{Reg, RegRef, Width};
use crate::ir::{Bin, Effect, Value};
use super::{Exec, Regs};

impl Exec<'_> {
    /// 命令の前のレジスタの部分 `at` の値 (上位は 0)。
    pub(super) fn old_part(&mut self, at: RegRef) -> Value {
        let reg = self.old.get(at.reg);
        self.b.extract(reg, at.part)
    }

    /// 命令の後のレジスタの部分 `at` を `value` にする (他の部分はそのまま)。
    pub(super) fn set_part(&mut self, at: RegRef, value: Value) {
        let reg = self.next.get(at.reg);
        let new = self.b.insert(reg, at.part, value);
        *self.next.slot(at.reg) = new;
    }

    /// 命令の後のレジスタ `reg` を `value` にする。
    pub(super) const fn set_reg(&mut self, reg: Reg, value: Value) {
        *self.next.slot(reg) = value;
    }

    /// セグメントの基底を足す前の実効アドレス (`regs` の値で)。
    pub(super) fn offset(&mut self, regs: Regs, mem: MemRef) -> Value {
        let mut sum = self.b.c(mem.disp);
        if let Some(base) = mem.base {
            sum = self.b.bin(Bin::Add, regs.get(base), sum);
        }
        if let Some((index, scale)) = mem.index {
            let scaled = self.b.bin_c(Bin::Shl, regs.get(index), u32::from(scale & 3));
            sum = self.b.bin(Bin::Add, sum, scaled);
        }
        self.wrap(sum, mem.addr)
    }

    /// 番地を番地の幅で回す。32 ビットならそのまま (式を足さない)。
    pub(super) fn wrap(&mut self, value: Value, addr: AddrSize) -> Value {
        match addr {
            AddrSize::A32 => value,
            AddrSize::A16 => self.b.bin_c(Bin::And, value, addr.mask()),
        }
    }

    /// セグメント `seg` の基底 (平らなら 0)。
    pub(super) fn segment(&mut self, seg: Seg) -> Value {
        match seg {
            Seg::Flat => self.b.c(0),
            Seg::Fs => self.fs,
            Seg::Gs => self.gs,
        }
    }

    /// レジスタ `regs` の値での `mem` の番地 (セグメントの基底を足した後)。平らなら基底は 0 で、足す式は要らない。
    pub(super) fn address(&mut self, regs: Regs, mem: MemRef) -> Value {
        let offset = self.offset(regs, mem);
        match mem.seg {
            Seg::Flat => offset,
            seg @ (Seg::Fs | Seg::Gs) => {
                let base = self.segment(seg);
                self.b.bin(Bin::Add, base, offset)
            }
        }
    }

    /// 命令の前の状態から読んだ `place` の幅 `width` の値 (メモリなら読み出しの作用を足す)。
    pub(super) fn read(&mut self, width: Width, place: Place) -> Value {
        match place {
            Place::Reg(reg) => self.old_part(reg),
            Place::Mem(mem) => {
                let addr = self.address(self.old, mem);
                self.b.load(width, addr)
            }
        }
    }

    /// 相手 `operand` の値 (即値は定数)。
    pub(super) fn operand(&mut self, width: Width, operand: Operand) -> Value {
        match operand {
            Operand::Place(place) => self.read(width, place),
            Operand::Imm(imm) => self.b.c(imm),
        }
    }

    /// `place` へ `value` を書く (レジスタなら命令の後の状態、メモリなら命令の書き込みを控える)。
    pub(super) fn write(&mut self, width: Width, place: Place, value: Value) {
        match place {
            Place::Reg(reg) => self.set_part(reg, value),
            Place::Mem(mem) => {
                let addr = self.address(self.old, mem);
                self.stage(width, addr, value);
            }
        }
    }

    /// 命令の書き込みを一つ控える。
    pub(super) const fn stage(&mut self, width: Width, addr: Value, value: Value) {
        self.store = Some(Effect::Store { width, addr, value });
    }

    /// ESP を 4 減らし、新しい ESP への `value` の書き込みを控える。
    pub(super) fn push(&mut self, value: Value) {
        let esp = self.b.bin_c(Bin::Sub, self.next.get(Reg::Esp), 4);
        self.set_reg(Reg::Esp, esp);
        self.store = Some(Effect::Store { width: Width::W32, addr: esp, value });
    }

    /// 命令の後の ESP から読んだ値。ESP を 4 進める。
    pub(super) fn pop(&mut self) -> Value {
        let esp = self.next.get(Reg::Esp);
        let value = self.b.load(Width::W32, esp);
        let after = self.b.bin_c(Bin::Add, esp, 4);
        self.set_reg(Reg::Esp, after);
        value
    }
}

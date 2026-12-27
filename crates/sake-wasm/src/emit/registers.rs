//! レジスタの影の読み書き。

use sake_cpu::{Part, Reg, RegRef};
use wasm_encoder::Instruction;
use super::{Emit, Local};

impl Emit {
    /// 命令の後のレジスタ全体 (この命令で書いていれば影)。
    pub(super) fn next_reg(&mut self, reg: Reg) {
        match self.shadow.regs.get(&reg.number()).copied() {
            Some(local) => self.get(local),
            None => self.old_reg(reg),
        }
    }

    /// 全体の値から `part` を取り出す (スタックの上の値に施す)。
    pub(super) fn extract(&mut self, part: Part) {
        match part {
            Part::Low8 => {
                self.konst(0xFF);
                self.op(Instruction::I32And);
            }
            Part::High8 => {
                self.konst(8);
                self.op(Instruction::I32ShrU);
                self.konst(0xFF);
                self.op(Instruction::I32And);
            }
            Part::Low16 => {
                self.konst(0xFFFF);
                self.op(Instruction::I32And);
            }
            Part::Full => {}
        }
    }

    /// 命令の前のレジスタの一部。
    pub(super) fn old_part(&mut self, at: RegRef) {
        self.old_reg(at.reg);
        self.extract(at.part);
    }

    /// レジスタの影 (無ければ命令の前の値で作る)。
    pub(super) fn shadow_reg(&mut self, reg: Reg) -> Local {
        if let Some(local) = self.shadow.regs.get(&reg.number()).copied() {
            return local;
        }
        self.old_reg(reg);
        let local = self.keep();
        self.shadow.regs.insert(reg.number(), local);
        local
    }

    /// `value` をレジスタの一部へ書く (影へ。他の部分は変えない)。
    pub(super) fn set_part(&mut self, at: RegRef, value: Local) {
        let shadow = self.shadow_reg(at.reg);
        let (keep, shift, mask) = match at.part {
            Part::Low8 => (!0xFFu32, 0, 0xFFu32),
            Part::High8 => (!0xFF00u32, 8, 0xFFu32),
            Part::Low16 => (!0xFFFFu32, 0, 0xFFFFu32),
            Part::Full => (0, 0, u32::MAX),
        };
        self.get(shadow);
        self.konst(keep);
        self.op(Instruction::I32And);
        self.get(value);
        self.konst(mask);
        self.op(Instruction::I32And);
        if shift != 0 {
            self.konst(shift);
            self.op(Instruction::I32Shl);
        }
        self.op(Instruction::I32Or);
        self.set(shadow);
    }

    /// `when` が 0 でなければ `value` をレジスタの一部へ書く。影は条件の外で作る (条件が
    /// 成り立たなかったときも、影が命令の前の値を持つように)。
    pub(super) fn set_part_when(&mut self, when: Local, at: RegRef, value: Local) {
        self.shadow_reg(at.reg);
        self.get(when);
        self.open_if();
        self.set_part(at, value);
        self.close();
    }

    /// `value` をレジスタ全体へ書く。
    pub(super) fn set_reg(&mut self, reg: Reg, value: Local) {
        self.set_part(RegRef { reg, part: Part::Full }, value);
    }
}

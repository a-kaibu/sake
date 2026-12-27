//! フラグの影の読み書き。

use wasm_encoder::Instruction;
use super::{Emit, Local};

impl Emit {
    /// EFLAGS の影の局所変数 (無ければ命令の前の値で作る)。
    pub(super) fn shadow_flags(&mut self) -> Local {
        if let Some(local) = self.shadow.flags {
            return local;
        }
        self.old_flags();
        let local = self.keep();
        self.shadow.flags = Some(local);
        local
    }

    /// 命令の後のフラグ。
    pub(super) fn next_flags(&mut self) {
        match self.shadow.flags {
            Some(local) => self.get(local),
            None => self.old_flags(),
        }
    }

    /// フラグの `mask` を `value` の同じビットにする (影へ)。`Update::apply` と同じ。
    pub(super) fn apply(&mut self, mask: Local, value: Local) {
        let flags = self.shadow_flags();
        self.get(flags);
        self.get(mask);
        self.op(Instruction::I32Const(-1));
        self.op(Instruction::I32Xor);
        self.op(Instruction::I32And);
        self.get(value);
        self.get(mask);
        self.op(Instruction::I32And);
        self.op(Instruction::I32Or);
        self.set(flags);
    }

    /// 定数の `mask` と `value` でフラグを書く。
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> ())]
    pub(super) fn apply_const(&mut self, mask: u32, value: u32) {
        let (m, v) = (self.temp(), self.temp());
        self.konst(mask);
        self.set(m);
        self.konst(value);
        self.set(v);
        self.apply(m, v);
    }

    /// 命令の前のフラグの `bit` が立っているか (スタックへ 0 か 1)。
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    pub(super) fn old_flag(&mut self, bit: u32) {
        self.old_flags();
        self.konst(bit);
        self.op(Instruction::I32And);
        self.op(Instruction::I32Const(0));
        self.op(Instruction::I32Ne);
    }
}

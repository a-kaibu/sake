//! 一つの命令の持ち上げ: 参照実行器 (sake-arm64 の `exec`) と同じ順に状態の値を置き換え、メモリへの書き込みは命令の最後に一つだけ置く。

use sake_arm64::inst::{Extend, Inst, MemSize, Operand, Shift};
use sake_arm64::{Gpr, Size};

use sake_num::{OrAbsent as _, Absent};
use crate::build::{Breadth, Builder};
use crate::exact::Settled;
use crate::ir::{Bin, V128, Value};

use super::flags::Flags;
use super::{Arm64, Effect};

mod data;
mod integer;
mod control;

/// 命令の区切りでの状態。
#[derive(Clone, Copy, Debug)]
pub(super) struct Now {
    /// X0 から X30。
    pub(super) x: [Value; 31],
    pub(super) sp: Value,
    pub(super) flags: Flags,
    pub(super) tpidr: Value,
    pub(super) tpidrro: Value,
    /// 排他の印の番地と大きさ。
    pub(super) held: [Value; 2],
    /// FPSR の値。
    pub(super) status: Value,
    /// FPCR の値。
    pub(super) control: Value,
    /// V0 から V31。
    pub(super) v: [V128; 32],
    /// SP が 16 の倍数だと、ブロックの中で分かっているか。
    pub(super) sp_aligned: bool,
}

impl Now {
    /// レジスタ `reg` の値。
    fn register(&self, reg: Gpr) -> Option<Value> {
        match reg {
            Gpr::X(index) => self.x.get(index.get()).copied(),
            Gpr::Sp => Some(self.sp),
            Gpr::Zero => None,
        }
    }
}

/// 一つの命令の途中。
pub(super) struct ArmExec<'a> {
    pub(super) b: &'a mut Builder<Arm64>,
    pub(super) now: Now,
    /// 命令の番地。
    pub(super) pc: u64,
    /// 命令の最後に行う書き込み。
    pub(super) store: Option<Effect>,
    /// 浮動小数点の計算のために、このブロックで確かめた事。
    pub(super) settled: &'a mut Settled,
}

impl ArmExec<'_> {
    /// レジスタ `reg` の 64 ビットの値。
    pub(super) fn reg(&mut self, reg: Gpr) -> Value {
        self.now.register(reg).absent_with(Absent::NotFound, || self.b.c(0))
    }

    /// 幅 `size` に切った `value`。
    pub(super) fn cut(&mut self, size: Size, value: Value) -> Value {
        match size {
            Size::W => self.b.bin_c(Bin::And, value, size.cover()),
            Size::X => value,
        }
    }

    /// レジスタ `reg` の幅 `size` に切った値。
    pub(super) fn part(&mut self, size: Size, reg: Gpr) -> Value {
        let value = self.reg(reg);
        self.cut(size, value)
    }

    /// レジスタを書く。SP が 16 の倍数かは分からなくなる。
    pub(super) fn set(&mut self, reg: Gpr, size: Size, value: Value) {
        let value = self.cut(size, value);
        match reg {
            Gpr::X(index) => {
                if let Some(slot) = self.now.x.get_mut(index.get()) {
                    *slot = value;
                }
            }
            Gpr::Sp => (self.now.sp, self.now.sp_aligned) = (value, false),
            Gpr::Zero => {}
        }
    }

    /// SP から `offset` 離れた番地を SP に書いた後、16 の倍数だと分かっていたことが保たれるか。
    pub(super) fn stays_aligned(&self, rn: Gpr, offset: u64) -> bool {
        rn == Gpr::Sp && self.now.sp_aligned && offset.is_multiple_of(16)
    }

    /// 定数だけずらした値 (幅の外のビットは呼ぶ側が切る)。
    #[flux_rs::spec(fn(&mut Self, Bin, Value, u32) -> Value)]
    fn by(&mut self, op: Bin, value: Value, amount: u32) -> Value {
        if amount == 0 { value } else { self.b.bin_n(op, value, amount) }
    }

    /// 量 `amount` (幅のビットの数より小さい) だけずらした値。幅の外のビットは意味を持たない。
    fn shift(&mut self, kind: Shift, size: Size, value: Value, amount: Value) -> Value {
        match kind {
            Shift::Lsl => self.b.bin(Bin::Shl, value, amount),
            Shift::Lsr => {
                let value = self.cut(size, value);
                self.b.bin(Bin::Shr, value, amount)
            }
            Shift::Asr => {
                let value = self.signed(size, value);
                self.b.bin(Bin::Sar, value, amount)
            }
            Shift::Ror => {
                let value = self.cut(size, value);
                let low = self.b.bin(Bin::Shr, value, amount);
                let bits = self.b.c(u64::from(size.bits()));
                let rest = self.b.bin(Bin::Sub, bits, amount);
                let high = self.b.bin(Bin::Shl, value, rest);
                self.b.bin(Bin::Or, low, high)
            }
        }
    }

    /// 幅 `size` の値を 64 ビットへ符号で広げた値。
    pub(super) fn signed(&mut self, size: Size, value: Value) -> Value {
        match size {
            Size::W => self.b.sign_extend(size, value),
            Size::X => value,
        }
    }

    /// `alu::extend` と同じ値。
    #[flux_rs::spec(fn(&mut Self, Extend, Value, u32) -> Value)]
    pub(super) fn extend(&mut self, kind: Extend, value: Value, amount: u32) -> Value {
        let value = match kind {
            Extend::Uxtb => self.b.bin_c(Bin::And, value, MemSize::B1.cover()),
            Extend::Uxth => self.b.bin_c(Bin::And, value, MemSize::B2.cover()),
            Extend::Uxtw => self.b.bin_c(Bin::And, value, MemSize::B4.cover()),
            Extend::Uxtx | Extend::Sxtx => value,
            Extend::Sxtb => self.b.sign_extend(MemSize::B1, value),
            Extend::Sxth => self.b.sign_extend(MemSize::B2, value),
            Extend::Sxtw => self.b.sign_extend(MemSize::B4, value),
        };
        self.by(Bin::Shl, value, amount)
    }

    /// 二つ目のオペランドの値。幅の外のビットは意味を持たない。
    fn operand(&mut self, size: Size, operand: Operand) -> Value {
        match operand {
            Operand::Imm(value) => self.b.c(value),
            Operand::Shifted { reg, shift: _, amount: 0 } => self.reg(reg),
            Operand::Shifted { reg, shift, amount } => {
                let value = self.reg(reg);
                let amount = self.b.c(u64::from(amount));
                self.shift(shift, size, value, amount)
            }
            Operand::Extended { reg, extend, amount } => {
                let value = self.reg(reg);
                self.extend(extend, value, amount)
            }
        }
    }

    /// 命令を持ち上げ、次の命令の番地を返す。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令なら `None` (足した値と作用は呼ぶ側が捨てる)
    /// - 後: 命令の作用と命令の後の状態を参照実行器と同じ意味で作り、次の命令の番地 @test(arm64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn execute(&mut self, inst: Inst) -> Option<Value> {
        match inst {
            Inst::Data(inst) => self.data(inst)?,
            Inst::Branch(inst) => return Some(self.branch(inst)),
            Inst::Memory(inst) => self.memory(inst),
            Inst::System(inst) => self.system(inst)?,
            Inst::Vector(inst) => self.vector(inst)?,
            Inst::Arrange(inst) => self.arrange(inst),
            Inst::Float(inst) => self.float(inst)?,
            Inst::VectorMemory(inst) => self.vector_memory(inst)?,
            Inst::Crypto(inst) => self.crypto(inst),
            Inst::SupervisorCall(_) | Inst::Breakpoint(_) => return None,
        }
        Some(self.b.c(self.pc.wrapping_add(4)))
    }

    /// 排他の印を消す。
    pub(super) fn release(&mut self) {
        let none = self.b.c(0);
        self.now.held = [none, none];
    }
}

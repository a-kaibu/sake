//! 一つの命令の持ち上げ: 参照実行器 (sake-arm64 の `exec`) と同じ順に状態の値を置き換え、メモリへの書き込みは命令の最後に一つだけ置く。

use sake_arm64::alu::field_move;
use sake_arm64::bits::ones;
use sake_arm64::exec::fixed;
use sake_arm64::fp::Status;
use sake_arm64::inst::{
    AddSub, Branch, CompareWith, Data, Extend, FieldFill, Inst, JumpKind, Logic, MemSize, MoveWide, Operand, Otherwise, SetFlags, Shift, System, SystemRegister, Unary,
    WritableRegister,
};
use sake_arm64::{Gpr, Index, Size};

use crate::build::{Breadth, Builder};
use crate::exact::Settled;
use crate::ir::{Bin, Node, Un, V128, Value, Wide};

use super::flags::Flags;
use super::{Arm64, Effect};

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
    ///
    /// # 契約
    /// - 拒む: いつも 0 のレジスタなら `None`
    /// - 後: `reg` の 64 ビットの値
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
    /// # 契約
    /// - 後: レジスタ `reg` の 64 ビットの値
    /// - 変える: self.b
    pub(super) fn reg(&mut self, reg: Gpr) -> Value {
        match self.now.register(reg) {
            Some(value) => value,
            None => self.b.c(0),
        }
    }

    /// # 契約
    /// - 後: 幅 `size` に切った `value`
    /// - 変える: self.b
    pub(super) fn cut(&mut self, size: Size, value: Value) -> Value {
        match size {
            Size::W => self.b.bin_c(Bin::And, value, size.cover()),
            Size::X => value,
        }
    }

    /// # 契約
    /// - 後: レジスタ `reg` の幅 `size` に切った値
    /// - 変える: self.b
    pub(super) fn part(&mut self, size: Size, reg: Gpr) -> Value {
        let value = self.reg(reg);
        self.cut(size, value)
    }

    /// レジスタを書く。SP が 16 の倍数かは分からなくなる。
    ///
    /// # 契約
    /// - 後: Cpu::set と同じ (`value` を幅 `size` に切って `reg` に書く)
    /// - 変える: self.b, self.now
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
    ///
    /// # 契約
    /// - 後: `offset` が 16 の倍数で、`rn` が 16 の倍数だと分かっている SP か
    ///
    /// 篩型で絞らない: 離れた量はどの値でも
    #[flux_rs::spec(fn(&Self, Gpr, u64) -> bool)]
    pub(super) fn stays_aligned(&self, rn: Gpr, offset: u64) -> bool {
        rn == Gpr::Sp && self.now.sp_aligned && offset.is_multiple_of(16)
    }

    /// 定数だけずらした値 (幅の外のビットは呼ぶ側が切る)。
    ///
    /// # 契約
    /// - 後: `value op amount` (0 なら `value` のまま)
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 量はどの値でも (シフトは巡回する)
    #[flux_rs::spec(fn(&mut Self, Bin, Value, u32) -> Value)]
    fn by(&mut self, op: Bin, value: Value, amount: u32) -> Value {
        if amount == 0 { value } else { self.b.bin_n(op, value, amount) }
    }

    /// 量 `amount` (幅のビットの数より小さい) だけずらした値。幅の外のビットは意味を持たない。
    ///
    /// # 契約
    /// - 前: `amount` は幅のビットの数より小さい @caller
    /// - 後: 幅の中のビットが `alu::shift` と同じ値
    /// - 変える: self.b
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

    /// # 契約
    /// - 後: 幅 `size` の値を 64 ビットへ符号で広げた値
    /// - 変える: self.b
    pub(super) fn signed(&mut self, size: Size, value: Value) -> Value {
        match size {
            Size::W => self.b.sign_extend(size, value),
            Size::X => value,
        }
    }

    /// # 契約
    /// - 後: `alu::extend` と同じ値
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 左へずらす量はどの値でも (シフトは巡回する)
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
    ///
    /// # 契約
    /// - 後: 幅の中のビットが参照実行器の operand と同じ値
    /// - 変える: self.b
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
    /// - 変える: self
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
            Inst::SupervisorCall(_) | Inst::Breakpoint(_) => return None,
        }
        Some(self.b.c(self.pc.wrapping_add(4)))
    }

    /// 値を計算する命令。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令 (CRC-32) なら `None`
    /// - 後: 参照実行器の data::execute と同じ
    /// - 変える: self
    fn data(&mut self, inst: Data) -> Option<()> {
        match inst {
            Data::Address { rd, page, offset } => {
                let base = if page { self.pc & !0xFFF } else { self.pc };
                let at = self.b.c(base.wrapping_add(offset));
                self.set(rd, Size::X, at);
            }
            Data::AddSub { op, size, flags, rd, rn, rhs } => self.add_sub(op, size, flags, rd, rn, rhs),
            Data::AddSubCarry { op, size, flags, rd, rn, rm } => {
                let (x, y) = (self.part(size, rn), self.reg(rm));
                let y = match op {
                    AddSub::Add => y,
                    AddSub::Sub => self.b.bin_c(Bin::Xor, y, u64::MAX),
                };
                let y = self.cut(size, y);
                let carry = self.now.flags.carry(self.b);
                let value = match flags {
                    SetFlags::Keep => {
                        let sum = self.b.bin(Bin::Add, x, y);
                        self.b.bin(Bin::Add, sum, carry)
                    }
                    SetFlags::Write => self.now.flags.add_carry(self.b, size, x, y, carry, None),
                };
                self.set(rd, size, value);
            }
            Data::Logic { op, size, flags, invert, rd, rn, rhs } => {
                let x = self.reg(rn);
                let y = self.operand(size, rhs);
                let y = if invert { self.b.bin_c(Bin::Xor, y, u64::MAX) } else { y };
                self.logic(op, size, flags, rd, [x, y]);
                if let (Gpr::Sp, Logic::And, false, Operand::Imm(mask)) = (rd, op, invert, rhs) {
                    self.now.sp_aligned = mask.is_multiple_of(16);
                }
            }
            Data::MoveWide { op, size, rd, imm, shift } => {
                let placed = imm.wrapping_shl(shift);
                let value = match op {
                    MoveWide::Not => self.b.c(!placed),
                    MoveWide::Zero => self.b.c(placed),
                    MoveWide::Keep => {
                        let old = self.reg(rd);
                        let kept = self.b.bin_c(Bin::And, old, !0xFFFF_u64.wrapping_shl(shift));
                        self.b.bin_c(Bin::Or, kept, placed)
                    }
                };
                self.set(rd, size, value);
            }
            Data::Bitfield { fill, size, rd, rn, immr, imms } => self.bitfield(fill, size, rd, rn, immr, imms),
            Data::Extract { size, rd, rn, rm, lsb } => self.extract(size, rd, rn, rm, lsb),
            Data::ShiftBy { shift, size, rd, rn, rm } => {
                let (value, amount) = (self.reg(rn), self.reg(rm));
                let amount = self.b.bin_n(Bin::And, amount, size.bits().wrapping_sub(1));
                let value = self.shift(shift, size, value, amount);
                self.set(rd, size, value);
            }
            Data::Divide { signed, size, rd, rn, rm } => self.divide(signed, size, rd, rn, rm),
            Data::Crc { .. } => return None,
            Data::Unary { op, size, rd, rn } => self.unary(op, size, rd, rn),
            Data::MultiplyAdd { op, size, rd, rn, rm, ra } => {
                let (x, y) = (self.reg(rn), self.reg(rm));
                self.multiply_add(op, size, rd, ra, x, y);
            }
            Data::MultiplyAddLong { op, signed, rd, rn, rm, ra } => {
                let kind = if signed { Extend::Sxtw } else { Extend::Uxtw };
                let (x, y) = (self.reg(rn), self.reg(rm));
                let (x, y) = (self.extend(kind, x, 0), self.extend(kind, y, 0));
                self.multiply_add(op, Size::X, rd, ra, x, y);
            }
            Data::MultiplyHigh { signed, rd, rn, rm } => {
                let (x, y) = (self.reg(rn), self.reg(rm));
                let high = self.b.bin(if signed { Bin::MulHigh } else { Bin::MulHighU }, x, y);
                self.set(rd, Size::X, high);
            }
            Data::Select { otherwise, size, cond, rd, rn, rm } => {
                let holds = self.now.flags.holds(self.b, cond);
                let (then, other) = (self.reg(rn), self.reg(rm));
                let other = match otherwise {
                    Otherwise::Same => other,
                    Otherwise::Increment => self.b.bin_n(Bin::Add, other, 1),
                    Otherwise::Invert => self.b.bin_c(Bin::Xor, other, u64::MAX),
                    Otherwise::Negate => {
                        let zero = self.b.c(0);
                        self.b.bin(Bin::Sub, zero, other)
                    }
                };
                let value = self.b.select(holds, then, other);
                self.set(rd, size, value);
            }
            Data::Compare { op, size, cond, rn, rhs, otherwise } => {
                let holds = self.now.flags.holds(self.b, cond);
                let x = self.part(size, rn);
                let y = match rhs {
                    CompareWith::Reg(reg) => self.part(size, reg),
                    CompareWith::Imm(value) => self.b.c(value),
                };
                match op {
                    AddSub::Add => self.now.flags.add(self.b, size, x, y),
                    AddSub::Sub => self.now.flags.sub(self.b, size, x, y),
                };
                self.now.flags.unless(self.b, holds, otherwise);
            }
        }
        Some(())
    }

    /// 足し算・引き算。
    ///
    /// # 契約
    /// - 後: 参照実行器の Data::AddSub と同じ
    /// - 変える: self
    fn add_sub(&mut self, op: AddSub, size: Size, flags: SetFlags, rd: Gpr, rn: Gpr, rhs: Operand) {
        let aligned = match rhs {
            Operand::Imm(offset) => size == Size::X && self.stays_aligned(rn, offset),
            Operand::Shifted { .. } | Operand::Extended { .. } => false,
        };
        let (x, y) = (self.reg(rn), self.operand(size, rhs));
        let value = match flags {
            SetFlags::Keep => self.b.bin(
                match op {
                    AddSub::Add => Bin::Add,
                    AddSub::Sub => Bin::Sub,
                },
                x,
                y,
            ),
            SetFlags::Write => {
                let (x, y) = (self.cut(size, x), self.cut(size, y));
                match op {
                    AddSub::Add => self.now.flags.add(self.b, size, x, y),
                    AddSub::Sub => self.now.flags.sub(self.b, size, x, y),
                }
            }
        };
        self.set(rd, size, value);
        if rd == Gpr::Sp {
            self.now.sp_aligned = aligned;
        }
    }

    /// ビットごとの演算。
    ///
    /// # 契約
    /// - 後: `rd` を `x op y` にし、`flags` が書くならその結果のフラグにする
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, Logic, Size, SetFlags, Gpr, [Value; _]) -> ())]
    fn logic(&mut self, op: Logic, size: Size, flags: SetFlags, rd: Gpr, [x, y]: [Value; 2]) {
        let value = self.b.bin(
            match op {
                Logic::And => Bin::And,
                Logic::Orr => Bin::Or,
                Logic::Eor => Bin::Xor,
            },
            x,
            y,
        );
        let value = self.cut(size, value);
        match flags {
            SetFlags::Keep => {}
            SetFlags::Write => self.now.flags.logic(self.b, size, value),
        }
        self.set(rd, size, value);
    }

    /// ビット欄の移動: 欄を下へ下ろすか、欄を上へ置く。
    ///
    /// # 契約
    /// - 後: 参照実行器の Data::Bitfield と同じ
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置は幅より小さい (解読が確かめる) が、幅ごとの上限は一つの篩型に書けない
    #[flux_rs::spec(fn(&mut Self, FieldFill, Size, Gpr, Gpr, u32, u32))]
    fn bitfield(&mut self, fill: FieldFill, size: Size, rd: Gpr, rn: Gpr, immr: u32, imms: u32) {
        let source = self.reg(rn);
        // 欄は imms - immr から下へ下ろした欄か、下の imms + 1 ビットを pos へ上げた欄。
        let lowers = imms >= immr;
        let pos = if lowers { 0 } else { size.bits().wrapping_sub(immr) };
        let value = match fill {
            FieldFill::Sign => {
                let up = 63u32.wrapping_sub(imms);
                let down = if lowers { up.wrapping_add(immr) } else { up.wrapping_sub(pos) };
                let top = self.by(Bin::Shl, source, up);
                self.by(Bin::Sar, top, down)
            }
            FieldFill::Zero | FieldFill::Keep => {
                let field = if lowers {
                    let down = self.by(Bin::Shr, source, immr);
                    self.b.bin_c(Bin::And, down, ones(imms.wrapping_sub(immr).wrapping_add(1)))
                } else {
                    let low = self.b.bin_c(Bin::And, source, ones(imms.wrapping_add(1)));
                    self.by(Bin::Shl, low, pos)
                };
                if fill == FieldFill::Zero {
                    field
                } else {
                    let masks = field_move(size, immr, imms);
                    let old = self.reg(rd);
                    let kept = self.b.bin_c(Bin::And, old, !(masks.copied & masks.span));
                    self.b.bin(Bin::Or, kept, field)
                }
            }
        };
        self.set(rd, size, value);
    }

    /// 二つのレジスタをつないだ値の途中。
    ///
    /// # 契約
    /// - 後: 参照実行器の Data::Extract と同じ
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置は幅より小さい (解読が確かめる) が、幅ごとの上限は一つの篩型に書けない
    #[flux_rs::spec(fn(&mut Self, Size, Gpr, Gpr, Gpr, u32))]
    fn extract(&mut self, size: Size, rd: Gpr, rn: Gpr, rm: Gpr, lsb: u32) {
        let low = self.part(size, rm);
        let value = if lsb == 0 {
            low
        } else {
            let high = self.reg(rn);
            let high = self.b.bin_n(Bin::Shl, high, size.bits().wrapping_sub(lsb));
            let low = self.b.bin_n(Bin::Shr, low, lsb);
            self.b.bin(Bin::Or, high, low)
        };
        self.set(rd, size, value);
    }

    /// 割り算。0 で割れば 0、符号つきの最小の値を -1 で割れば最小の値。商の無い入力の答えは、[`Wide`] の値に頼らずここで選ぶ。
    ///
    /// # 契約
    /// - 後: 参照実行器の Data::Divide と同じ
    /// - 変える: self
    fn divide(&mut self, signed: bool, size: Size, rd: Gpr, rn: Gpr, rm: Gpr) {
        let (divisor, value) = if signed {
            let (x, y) = (self.reg(rn), self.reg(rm));
            let (x, y) = (self.signed(size, x), self.signed(size, y));
            let sign = self.b.bin_n(Bin::Sar, x, 63);
            let quotient = self.b.push(Node::Wide(Wide::DivS, sign, x, y));
            let value = match size {
                // W の商はいつも 64 ビットに収まる。
                Size::W => quotient,
                Size::X => {
                    let over = self.b.push(Node::Wide(Wide::OverS, sign, x, y));
                    self.b.select(over, x, quotient)
                }
            };
            (y, value)
        } else {
            let (x, y) = (self.part(size, rn), self.part(size, rm));
            let zero = self.b.c(0);
            (y, self.b.push(Node::Wide(Wide::DivU, zero, x, y)))
        };
        let zero = self.b.c(0);
        let value = self.b.select(divisor, value, zero);
        self.set(rd, size, value);
    }

    /// 並べ替えと数え上げ。
    ///
    /// # 契約
    /// - 後: 参照実行器の Data::Unary と同じ
    /// - 変える: self
    fn unary(&mut self, op: Unary, size: Size, rd: Gpr, rn: Gpr) {
        const BITS: [(u64, u32); 3] = [(0x5555_5555_5555_5555, 1), (0x3333_3333_3333_3333, 2), (0x0F0F_0F0F_0F0F_0F0F, 4)];
        const BYTES: (u64, u32) = (0x00FF_00FF_00FF_00FF, 8);
        const HALVES: (u64, u32) = (0x0000_FFFF_0000_FFFF, 16);
        const WORDS: (u64, u32) = (0xFFFF_FFFF, 32);
        let whole = if size == Size::X { Some(WORDS) } else { None };
        let value = self.reg(rn);
        let unused = 64u32.wrapping_sub(size.bits());
        let value = match op {
            Unary::ReverseBits => self.swaps(value, BITS.into_iter().chain([BYTES, HALVES]).chain(whole)),
            Unary::ReverseBytes => self.swaps(value, [BYTES, HALVES].into_iter().chain(whole)),
            Unary::ReverseBytesIn16 => self.swaps(value, [BYTES]),
            Unary::ReverseBytesIn32 => self.swaps(value, [BYTES, HALVES]),
            Unary::LeadingZeros => {
                let value = self.cut(size, value);
                let count = self.b.push(Node::Un(Un::Clz, value));
                self.by(Bin::Sub, count, unused)
            }
            Unary::LeadingSigns => {
                let value = self.signed(size, value);
                let next = self.b.bin_n(Bin::Shl, value, 1);
                let changes = self.b.bin(Bin::Xor, value, next);
                // 全て同じビットでも、幅より 1 小さい数で止まるように 1 を立てておく。
                let changes = self.b.bin_n(Bin::Or, changes, 1);
                let count = self.b.push(Node::Un(Un::Clz, changes));
                self.by(Bin::Sub, count, unused)
            }
        };
        self.set(rd, size, value);
    }

    /// 隣り合う組を入れ替える段を順に施す。段は、組の下の側のビットと、組の幅。
    ///
    /// # 契約
    /// - 後: 段ごとに、組の下の側と上の側を入れ替えた値
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 段の表の値
    #[flux_rs::spec(fn<I>(&mut Self, Value, I) -> Value)]
    fn swaps<I: IntoIterator<Item = (u64, u32)>>(&mut self, value: Value, stages: I) -> Value {
        stages.into_iter().fold(value, |value, (mask, by)| {
            let down = self.b.bin_n(Bin::Shr, value, by);
            let down = self.b.bin_c(Bin::And, down, mask);
            let up = self.b.bin_c(Bin::And, value, mask);
            let up = self.b.bin_n(Bin::Shl, up, by);
            self.b.bin(Bin::Or, down, up)
        })
    }

    /// 積和。
    ///
    /// # 契約
    /// - 後: `rd` を `ra ± x * y` (幅 `size` に切った値) にする
    /// - 変える: self
    fn multiply_add(&mut self, op: AddSub, size: Size, rd: Gpr, ra: Gpr, x: Value, y: Value) {
        let product = self.b.bin(Bin::Mul, x, y);
        let base = self.reg(ra);
        let value = self.b.bin(
            match op {
                AddSub::Add => Bin::Add,
                AddSub::Sub => Bin::Sub,
            },
            base,
            product,
        );
        self.set(rd, size, value);
    }

    /// 分岐を持ち上げ、次の命令の番地を返す。
    ///
    /// # 契約
    /// - 後: 参照実行器の data::branch と同じ状態にし、次の命令の番地
    /// - 変える: self
    fn branch(&mut self, inst: Branch) -> Value {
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
    ///
    /// # 契約
    /// - 後: `link` なら X30 を次の命令の番地にする
    /// - 変える: self
    fn link(&mut self, link: bool) {
        if link {
            let back = self.b.c(self.pc.wrapping_add(4));
            self.set(Gpr::X(Index::LR), Size::X, back);
        }
    }

    /// システムの命令。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令なら `None`
    /// - 後: 参照実行器の system と同じ
    /// - 変える: self
    fn system(&mut self, inst: System) -> Option<()> {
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
                    WritableRegister::FloatControl => return None,
                }
            }
            System::DataCache { op: _, rt } => {
                let addr = self.reg(rt);
                self.b.effect(Effect::Load { size: MemSize::B1, addr });
            }
            System::ZeroBlock(_) | System::InvalidateCode(_) => return None,
        }
        Some(())
    }

    /// 排他の印を消す。
    ///
    /// # 契約
    /// - 後: 印が無い状態にする
    /// - 変える: self
    pub(super) fn release(&mut self) {
        let none = self.b.c(0);
        self.now.held = [none, none];
    }
}

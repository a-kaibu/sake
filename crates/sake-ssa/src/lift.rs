//! 持ち上げ: 命令の列 (sake-cpu の解読) から一つのブロックを作る。
//!
//! 命令の意味は参照実行器 (sake-cpu の `exec`) の `Ctx::execute` と同じ順に写す: 読み出しは
//! 命令の前の状態 (`old`) から、書き込みは命令の後の状態 (`next`) へ、メモリへの書き込みは
//! 命令の最後に一つだけ。持ち上げない命令の前でブロックを終える ([`Stop`])。

use alloc::vec::Vec;

use sake_cpu::alu::Shift;
use sake_cpu::exec::{Bus, Gate, fetch_decode};
use sake_cpu::inst::{Alu, Count, MemRef, Op, Place, Seg, Unary, Value as Operand};
use sake_cpu::{Flags, Part, Reg, RegRef, Width};

use crate::build::{Builder, Shift3};
use crate::ir::{Bin, Block, Code, Effect, Input, Node, State, Step, Stop, Value};

mod control;

/// 一つのブロックの命令の数の上限。
pub const LIMIT: usize = 64;

/// 分岐・呼び出し・復帰か (持ち上げたら、行き先が一つに決まって続けて辿れる時のほかは、ブロックは
/// この命令で終わる)。
#[must_use]
pub const fn branches(op: Op) -> bool {
    match op {
        Op::Jmp { .. } | Op::Jcc { .. } | Op::Call { .. } | Op::Ret { .. } | Op::Loop { .. } => true,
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
        | Op::Into => false,
    }
}

const fn shift3(op: Shift) -> Option<Shift3> {
    match op {
        Shift::Shl => Some(Shift3::Shl),
        Shift::Shr => Some(Shift3::Shr),
        Shift::Sar => Some(Shift3::Sar),
        Shift::Rol | Shift::Ror | Shift::Rcl | Shift::Rcr => None,
    }
}

/// `start` からのブロックを作る。命令は `bus` から読む (読めない命令の前で終わる)。`gate` の範囲に
/// ある命令 (最初の命令を除く) の前でも終わる。
///
/// 分岐の行き先が一つの定数に決まれば (直接の jmp・call と、同じブロックの call が積んだ戻り先へ
/// 戻る ret)、行き先が最初の命令と同じ頁にあり、まだ持ち上げていないアドレスで、最初の命令でない
/// 限り、その先を続けて持ち上げる (呼び出しの境を越えたブロック)。
pub fn lift<B: Bus>(bus: &mut B, start: u32, gate: Option<Gate>) -> Block {
    let mut b = Builder::default();
    let regs = Reg::ALL.map(|reg| b.push(Node::Input(Input::Reg(reg))));
    let flags = b.push(Node::Input(Input::Flags));
    let fs = b.push(Node::Input(Input::FsBase));
    let gs = b.push(Node::Input(Input::GsBase));
    let mut lifter = Lifter { b, now: Regs { regs, flags }, fs, gs, steps: Vec::new() };
    let mut eip = start;
    let mut cover = Cover::new(start);
    let mut visited: Vec<u32> = Vec::new();
    let stop = loop {
        if lifter.steps.len() >= LIMIT {
            break Stop::Limit;
        }
        if !lifter.steps.is_empty() && gate.is_some_and(|gate| gate.contains(eip)) {
            break Stop::Gate;
        }
        let Ok(inst) = fetch_decode(bus, eip) else { break Stop::Undecodable };
        let next = eip.wrapping_add(u32::from(inst.len));
        if !lifter.instruction(inst.op, next) {
            break Stop::Unlifted;
        }
        cover.add(eip, inst.len);
        visited.push(eip);
        eip = next;
        if branches(inst.op) {
            match lifter.follow(start, &visited) {
                Some(target) => eip = target,
                None => break Stop::Branch,
            }
        }
    };
    Block { start, code: cover.code(), nodes: lifter.b.nodes, effects: lifter.b.effects, steps: lifter.steps, stop }
}

/// 頁の大きさのビット数。
const PAGE_BITS: u32 = 12;

/// 持ち上げた命令のバイトを覆う範囲。最初の命令の頁の先頭からの位置で持つ (続けて辿る分岐の先は
/// 同じ頁にあり、命令の数は [`LIMIT`] までなので、位置は回らない)。
struct Cover {
    page: u32,
    low: u32,
    high: u32,
}

impl Cover {
    const fn new(start: u32) -> Self {
        let page = start >> PAGE_BITS << PAGE_BITS;
        let at = start.wrapping_sub(page);
        Self { page, low: at, high: at }
    }

    fn add(&mut self, eip: u32, len: u8) {
        let at = eip.wrapping_sub(self.page);
        self.low = self.low.min(at);
        self.high = self.high.max(at.saturating_add(u32::from(len)));
    }

    const fn code(&self) -> Code {
        Code { start: self.page.wrapping_add(self.low), bytes: self.high.saturating_sub(self.low) }
    }
}

/// レジスタと EFLAGS の値。
#[derive(Clone, Copy, Debug)]
struct Regs {
    regs: [Value; 8],
    flags: Value,
}

impl Regs {
    fn slot(&mut self, reg: Reg) -> &mut Value {
        let [eax, ecx, edx, ebx, esp, ebp, esi, edi] = &mut self.regs;
        match reg {
            Reg::Eax => eax,
            Reg::Ecx => ecx,
            Reg::Edx => edx,
            Reg::Ebx => ebx,
            Reg::Esp => esp,
            Reg::Ebp => ebp,
            Reg::Esi => esi,
            Reg::Edi => edi,
        }
    }

    fn get(mut self, reg: Reg) -> Value {
        *self.slot(reg)
    }
}

struct Lifter {
    b: Builder,
    now: Regs,
    fs: Value,
    gs: Value,
    steps: Vec<Step>,
}

impl Lifter {
    /// 一つの命令を足す。持ち上げない命令なら、何も足さずに `false`。
    fn instruction(&mut self, op: Op, next: u32) -> bool {
        let (nodes, effects) = (self.b.nodes.len(), self.b.effects.len());
        let first = u32::try_from(effects).unwrap_or(u32::MAX);
        let mut exec = Exec { b: &mut self.b, old: self.now, next: self.now, fs: self.fs, gs: self.gs, store: None };
        let eip = if branches(op) {
            exec.branch(op, next)
        } else if exec.body(op) {
            Some(exec.b.c(next))
        } else {
            None
        };
        let Some(eip) = eip else {
            self.b.nodes.truncate(nodes);
            self.b.effects.truncate(effects);
            return false;
        };
        let after = exec.next;
        if let Some((width, addr, value)) = exec.store {
            self.b.effects.push(Effect::Store { width, addr, value });
        }
        let end = u32::try_from(self.b.effects.len()).unwrap_or(u32::MAX);
        self.now = after;
        self.steps.push(Step { first, end, after: State { regs: after.regs, flags: after.flags, eip } });
        true
    }
}

/// 一つの命令の持ち上げの文脈 (参照実行器の `Ctx` と同じ形)。
struct Exec<'a> {
    b: &'a mut Builder,
    old: Regs,
    next: Regs,
    fs: Value,
    gs: Value,
    store: Option<(Width, Value, Value)>,
}

const fn accumulator(width: Width) -> RegRef {
    RegRef::low(width, Reg::Eax)
}

const AH: RegRef = RegRef { reg: Reg::Eax, part: Part::High8 };

/// LAHF・SAHF が扱うフラグ (SF・ZF・AF・PF・CF)。
const LAHF: u32 = Flags::SF | Flags::ZF | Flags::AF | Flags::PF | Flags::CF;

impl Exec<'_> {
    fn old_part(&mut self, at: RegRef) -> Value {
        let reg = self.old.get(at.reg);
        self.b.extract(reg, at.part)
    }

    fn set_part(&mut self, at: RegRef, value: Value) {
        let reg = self.next.get(at.reg);
        let new = self.b.insert(reg, at.part, value);
        *self.next.slot(at.reg) = new;
    }

    fn set_reg(&mut self, reg: Reg, value: Value) {
        *self.next.slot(reg) = value;
    }

    /// セグメントの基底を足す前の実効アドレス (`regs` の値で)。
    fn offset(&mut self, regs: Regs, mem: MemRef) -> Value {
        let mut sum = self.b.c(mem.disp);
        if let Some(base) = mem.base {
            sum = self.b.bin(Bin::Add, regs.get(base), sum);
        }
        if let Some((index, scale)) = mem.index {
            let scaled = self.b.bin_c(Bin::Shl, regs.get(index), u32::from(scale & 3));
            sum = self.b.bin(Bin::Add, sum, scaled);
        }
        sum
    }

    fn segment(&mut self, seg: Seg) -> Value {
        match seg {
            Seg::Flat => self.b.c(0),
            Seg::Fs => self.fs,
            Seg::Gs => self.gs,
        }
    }

    fn address(&mut self, regs: Regs, mem: MemRef) -> Value {
        let offset = self.offset(regs, mem);
        let base = self.segment(mem.seg);
        self.b.bin(Bin::Add, base, offset)
    }

    fn read(&mut self, width: Width, place: Place) -> Value {
        match place {
            Place::Reg(reg) => self.old_part(reg),
            Place::Mem(mem) => {
                let addr = self.address(self.old, mem);
                self.b.load(width, addr)
            }
        }
    }

    fn operand(&mut self, width: Width, operand: Operand) -> Value {
        match operand {
            Operand::Place(place) => self.read(width, place),
            Operand::Imm(imm) => self.b.c(imm),
        }
    }

    fn write(&mut self, width: Width, place: Place, value: Value) {
        match place {
            Place::Reg(reg) => self.set_part(reg, value),
            Place::Mem(mem) => {
                let addr = self.address(self.old, mem);
                self.store = Some((width, addr, value));
            }
        }
    }

    /// STATUS のフラグを `value` にする。
    fn status(&mut self, mask: u32, value: Value) {
        self.next.flags = self.b.with(self.next.flags, mask, value);
    }

    fn carry(&mut self) -> Value {
        self.b.flag(self.old.flags, Flags::CF)
    }

    fn push(&mut self, value: Value) {
        let esp = self.b.bin_c(Bin::Sub, self.next.get(Reg::Esp), 4);
        self.set_reg(Reg::Esp, esp);
        self.store = Some((Width::W32, esp, value));
    }

    fn pop(&mut self) -> Value {
        let esp = self.next.get(Reg::Esp);
        let value = self.b.load(Width::W32, esp);
        let after = self.b.bin_c(Bin::Add, esp, 4);
        self.set_reg(Reg::Esp, after);
        value
    }

    fn cond(&mut self, cond: sake_cpu::alu::Cond) -> Value {
        self.b.cond(cond, self.old.flags)
    }

    fn alu(&mut self, op: Alu, width: Width, dst: Place, src: Operand) {
        let a = self.read(width, dst);
        let b = self.operand(width, src);
        let zero = self.b.c(0);
        let (result, flags) = match op {
            Alu::Add => self.b.add(width, a, b, zero),
            Alu::Adc => {
                let carry = self.carry();
                self.b.add(width, a, b, carry)
            }
            Alu::Sub | Alu::Cmp => self.b.sub(width, a, b, zero),
            Alu::Sbb => {
                let carry = self.carry();
                self.b.sub(width, a, b, carry)
            }
            Alu::And | Alu::Or | Alu::Xor => {
                let bin = match op {
                    Alu::And => Bin::And,
                    Alu::Or => Bin::Or,
                    Alu::Xor | Alu::Add | Alu::Adc | Alu::Sub | Alu::Cmp | Alu::Sbb => Bin::Xor,
                };
                let raw = self.b.bin(bin, a, b);
                self.b.logic(width, raw)
            }
        };
        self.status(Flags::STATUS, flags);
        match op {
            Alu::Cmp => {}
            Alu::Add | Alu::Or | Alu::Adc | Alu::Sbb | Alu::And | Alu::Sub | Alu::Xor => self.write(width, dst, result),
        }
    }

    fn unary(&mut self, op: Unary, width: Width, dst: Place) {
        let a = self.read(width, dst);
        let zero = self.b.c(0);
        let one = self.b.c(1);
        let result = match op {
            Unary::Inc | Unary::Dec => {
                let (result, flags) = match op {
                    Unary::Inc => self.b.add(width, a, one, zero),
                    Unary::Dec | Unary::Not | Unary::Neg => self.b.sub(width, a, one, zero),
                };
                self.status(Flags::STATUS & !Flags::CF, flags);
                result
            }
            Unary::Neg => {
                let (result, flags) = self.b.sub(width, zero, a, zero);
                self.status(Flags::STATUS, flags);
                result
            }
            Unary::Not => {
                let inverted = self.b.bin_c(Bin::Xor, a, u32::MAX);
                self.b.bin_c(Bin::And, inverted, width.mask())
            }
        };
        self.write(width, dst, result);
    }

    fn shift(&mut self, op: Shift3, width: Width, dst: Place, count: Count) {
        let a = self.read(width, dst);
        let a = self.b.bin_c(Bin::And, a, width.mask());
        let result = match count {
            Count::Imm(imm) => {
                let count = u32::from(imm) % 32;
                if count == 0 {
                    a
                } else {
                    let count = self.b.c(count);
                    let (result, flags) = self.b.shift(op, width, a, count);
                    self.status(Flags::STATUS, flags);
                    result
                }
            }
            Count::Cl => {
                let count = self.b.bin_c(Bin::And, self.old.get(Reg::Ecx), 31);
                let (result, flags) = self.b.shift(op, width, a, count);
                let before = self.next.flags;
                self.status(Flags::STATUS, flags);
                // 回数が 0 ならフラグは変わらない (結果は a のまま)。
                let zero = self.b.c(0);
                let none = self.b.bin(Bin::Eq, count, zero);
                self.next.flags = self.b.select(none, before, self.next.flags);
                result
            }
        };
        self.write(width, dst, result);
    }

    /// 分岐でない命令。持ち上げない命令なら `false`。
    fn body(&mut self, op: Op) -> bool {
        match op {
            Op::Alu { op, width, dst, src } => self.alu(op, width, dst, src),
            Op::Test { width, a, b } => {
                let a = self.read(width, a);
                let b = self.operand(width, b);
                let raw = self.b.bin(Bin::And, a, b);
                let (_, flags) = self.b.logic(width, raw);
                self.status(Flags::STATUS, flags);
            }
            Op::Mov { width, dst, src } => {
                let value = self.operand(width, src);
                self.write(width, dst, value);
            }
            Op::MovExtend { signed, width: _, from, dst, src } => {
                let value = self.read(from, src);
                let value = if signed { self.b.sign_extend(from, value) } else { value };
                self.set_part(dst, value);
            }
            Op::Lea { dst, mem } => {
                let offset = self.offset(self.old, mem);
                self.set_part(dst, offset);
            }
            Op::Xchg { width, a, b } => {
                let value = self.read(width, a);
                let other = self.old_part(b);
                self.set_part(b, value);
                self.write(width, a, other);
            }
            Op::Unary { op, width, dst } => self.unary(op, width, dst),
            Op::Shift { op, width, dst, count } => {
                let Some(op) = shift3(op) else { return false };
                self.shift(op, width, dst, count);
            }
            Op::Setcc { cond, dst } => {
                let value = self.cond(cond);
                self.write(Width::W8, dst, value);
            }
            Op::Cmov { cond, width, dst, src } => {
                let value = self.read(width, src);
                let holds = self.cond(cond);
                let before = self.next.get(dst.reg);
                let moved = self.b.insert(before, dst.part, value);
                let chosen = self.b.select(holds, moved, before);
                self.set_reg(dst.reg, chosen);
            }
            Op::Push { src } => {
                let value = self.operand(Width::W32, src);
                self.push(value);
            }
            Op::Pop { dst } => {
                let value = self.pop();
                match dst {
                    Place::Reg(reg) => self.set_part(reg, value),
                    // メモリの宛先のアドレスは、ESP を進めた後の値で計算する。
                    Place::Mem(mem) => {
                        let addr = self.address(self.next, mem);
                        self.store = Some((Width::W32, addr, value));
                    }
                }
            }
            Op::Leave => {
                self.set_reg(Reg::Esp, self.old.get(Reg::Ebp));
                let ebp = self.pop();
                self.set_reg(Reg::Ebp, ebp);
            }
            Op::Lahf
            | Op::Sahf
            | Op::Flag(_)
            | Op::Extend { .. }
            | Op::SignSplit { .. }
            | Op::Xlat { .. }
            | Op::Bswap { .. }
            | Op::Nop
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
            | Op::Ret { .. } => return self.register_ops(op),
        }
        true
    }

}

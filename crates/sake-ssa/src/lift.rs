//! 持ち上げ: 命令の列 (sake-cpu の解読) から一つのブロックを作る。
//!
//! 命令の意味は参照実行器 (sake-cpu の `exec`) の `Ctx::execute` と同じ順に写す: 読み出しは
//! 命令の前の状態 (`old`) から、書き込みは命令の後の状態 (`next`) へ、メモリへの書き込みは
//! 命令の最後に一つだけ。持ち上げない命令の前でブロックを終える ([`Stop`])。

use alloc::vec::Vec;

use sake_cpu::alu::Shift;
use sake_cpu::inst::{Atomicity, Op, Place, SelectorMove, StackOp};
use sake_cpu::{Reg, Width};

use crate::build::{Builder, Shift3};
use crate::flags::{Carry, Rep, Status};
use crate::ir::{Bin, Effect, State, Step, Stop, Value};
use crate::support::{Support, support};

mod control;
mod mmx;
mod outline;
mod sse;
mod string;
mod x87;

pub use self::outline::{Ending, Outline, outline};
pub(crate) use self::outline::outlined;
pub use self::mmx::lifted as mmx_lifted;
pub(crate) use self::mmx::carried as mmx_carried;
pub use self::sse::lifted as sse_lifted;
pub use self::x87::lifted as x87_lifted;

mod operand;
mod arith;
mod entry;
pub use self::entry::{lift, lift_recycling, lift_bytes};
pub(crate) use self::entry::{walk};

/// 次の命令が、作りかけのブロックに入るか ([`Extent::take`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// 入り、ブロックは続く。
    Inside,
    /// 入り、ブロックはこの命令で終わる (分岐・呼び出し・復帰)。
    Last,
    /// 入らない。ブロックはこの命令の前で、この理由で終わる。
    Before(Stop),
}

/// ブロックの区切りを命令の種類から決める所。持ち上げと、翻訳する前に参照実行器で走らせる区切り (sake-wasm) が同じ答えを使う。二つの
/// 区切りが違うと、参照実行器で走らせた間に数えた入口が翻訳したブロックの途中の命令になり、一つのブロックをその途中の命令ごとに訳し直す。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extent {
    /// x87 の命令が入った。
    x87: bool,
    /// MMX の命令が入った。
    mmx: bool,
}

impl Extent {
    /// 次の命令 `op` をブロックに入れるかを決める。
    ///
    /// # 契約
    /// - 後: 逆の方の組 (x87 と MMX) の命令が既に入っていれば Before(Shared)、持ち上げない命令なら Before(Unlifted)、分岐・呼び出し・復帰なら Last、それ以外は Inside @test(the_extent_ends_where_the_lifter_does) @test(x87_and_mmx_never_share_a_block)
    pub const fn take(&mut self, op: Op) -> Reach {
        // x87 と MMX は同じレジスタを違う形で持つので、逆の方の命令からは次のブロックにする。
        self.x87 |= matches!(op, Op::X87(_));
        // メモリから読む CVTPI2PS・CVTPI2PD は MM レジスタにも x87 の状態にも触れないので、x87 と同じブロックに入る。
        self.mmx |= matches!(op, Op::Mmx(mmx) if !matches!(mmx, sake_cpu::inst::mmx::Mmx::FromInts { src: sake_cpu::inst::mmx::Mm::Mem(_), .. }));
        if self.x87 && self.mmx {
            return Reach::Before(Stop::Shared);
        }
        match support(op) {
            Support::Body => Reach::Inside,
            Support::Branch => Reach::Last,
            Support::Stops(_) => Reach::Before(Stop::Unlifted),
        }
    }
}

/// SHL・SHR・SAR の持ち上げるシフト。
const fn shift3(op: Shift) -> Option<Shift3> {
    match op {
        Shift::Shl => Some(Shift3::Shl),
        Shift::Shr => Some(Shift3::Shr),
        Shift::Sar => Some(Shift3::Sar),
        Shift::Rol | Shift::Ror | Shift::Rcl | Shift::Rcr => None,
    }
}

/// レジスタの値。
#[derive(Clone, Copy, Debug)]
struct Regs {
    regs: [Value; 8],
}

impl Regs {
    /// レジスタ `reg` の値の置き場。
    const fn slot(&mut self, reg: Reg) -> &mut Value {
        match reg {
            Reg::Eax => &mut self.regs[0],
            Reg::Ecx => &mut self.regs[1],
            Reg::Edx => &mut self.regs[2],
            Reg::Ebx => &mut self.regs[3],
            Reg::Esp => &mut self.regs[4],
            Reg::Ebp => &mut self.regs[5],
            Reg::Esi => &mut self.regs[6],
            Reg::Edi => &mut self.regs[7],
        }
    }

    /// レジスタ `reg` の値。
    const fn get(mut self, reg: Reg) -> Value {
        *self.slot(reg)
    }
}

struct Lifter {
    b: Builder,
    now: Regs,
    /// 今の EFLAGS の表し方。
    rep: Rep<Width>,
    /// 状態フラグの外のビットが正しい値。
    env: Value,
    /// CF の由来。
    carry: Carry<Width>,
    fs: Value,
    gs: Value,
    steps: Vec<Step>,
}

impl Lifter {
    /// 一つの命令を足す。持ち上げない命令なら、何も足さずに `false`。
    #[flux_rs::spec(fn(&mut Self, Op, Atomicity, u8, u32) -> bool)]
    fn instruction(&mut self, op: Op, atomicity: Atomicity, len: u8, next: u32) -> bool {
        let mark = self.b.mark();
        let at = next.wrapping_sub(u32::from(len));
        let mut exec = Exec { b: &mut self.b, old: self.now, next: self.now, fs: self.fs, gs: self.gs, store: None, flags: Status::new(self.rep, self.env, self.carry), at, len };
        let eip = match support(op) {
            Support::Branch => exec.branch(op, next),
            Support::Body => exec.body(op).then(|| exec.b.c(next)),
            Support::Stops(_) => None,
        };
        let (after, (flags, lazy, rep, env, carry), store) = (exec.next, exec.flags.finish(), exec.store);
        let Some((eip, first, end)) = self.b.close(mark, eip, store) else { return false };
        (self.now, self.rep, self.env, self.carry) = (after, rep, env, carry);
        self.steps.push(Step { first, end, after: State { regs: after.regs, flags, eip }, atomicity, lazy });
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
    /// 命令の最後に足すメモリへの書き込み (書き込みか広い書き込み)。
    store: Option<Effect>,
    /// EFLAGS。
    flags: Status<Width>,
    /// 命令の番地。
    at: u32,
    /// 命令のバイト数。
    len: u8,
}



impl Exec<'_> {
    /// 分岐でない命令。持ち上げない命令なら `false`。
    ///
    /// # 契約
    /// - 後: 分岐でない命令 `op` を写して `true`。持ち上げない命令なら `false` (呼び出し側が作ったものを戻す) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    fn body(&mut self, op: Op) -> bool {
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
            Op::MovExtend { sign, width: _, from, dst, src } => {
                let value = self.read(from, src);
                let value = if sign.is_signed() { self.b.sign_extend(from, value) } else { value };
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
            Op::Xadd { width, dst, src } => self.xadd(width, dst, src),
            Op::Cmpxchg { width, dst, src } => self.cmpxchg(width, dst, src),
            Op::Cmpxchg8b { mem } => self.cmpxchg8b(mem),
            Op::Unary { op, width, dst } => self.unary(op, width, dst),
            Op::Sse(op) => return self.sse(op),
            Op::X87(op) => return self.x87(op, self.at, self.len),
            Op::Mmx(op) => return self.mmx(op, self.at, self.len),
            Op::Shift { op, width, dst, count } => {
                match op {
                    Shift::Rol => self.rotate(true, width, dst, count),
                    Shift::Ror => self.rotate(false, width, dst, count),
                    Shift::Rcl | Shift::Rcr | Shift::Shl | Shift::Shr | Shift::Sar => {
                        let Some(op) = shift3(op) else { return false };
                        self.shift(op, width, dst, count);
                    }
                }
            }
            Op::Setcc { cond, dst } => {
                let value = self.flags.cond(self.b, cond);
                self.write(Width::W8, dst, value);
            }
            Op::Cmov { cond, width, dst, src } => {
                let value = self.read(width, src);
                let holds = self.flags.cond(self.b, cond);
                let before = self.next.get(dst.reg);
                let moved = self.b.insert(before, dst.part, value);
                let chosen = self.b.select(holds, moved, before);
                self.set_reg(dst.reg, chosen);
            }
            Op::Stack(StackOp::Push { src }) => {
                let value = self.operand(Width::W32, src);
                self.push(value);
            }
            Op::Stack(StackOp::Pop { dst }) => {
                let value = self.pop();
                match dst {
                    Place::Reg(reg) => self.set_part(reg, value),
                    // メモリの宛先のアドレスは、ESP を進めた後の値で計算する。
                    Place::Mem(mem) => {
                        let addr = self.address(self.next, mem);
                        self.stage(Width::W32, addr, value);
                    }
                }
            }
            Op::Leave => {
                self.set_reg(Reg::Esp, self.old.get(Reg::Ebp));
                let ebp = self.pop();
                self.set_reg(Reg::Ebp, ebp);
            }
            Op::Str { op, width, rep, seg, addr } => return self.string(op, width, rep, seg, addr),
            Op::DoubleShift { left, width: Width::W32, dst, src, count } => self.double_shift(left, dst, src, count),
            Op::Lahf
            | Op::Sahf
            | Op::Flag(_)
            | Op::Extend { .. }
            | Op::SignSplit { .. }
            | Op::Xlat { .. }
            | Op::Bswap { .. }
            | Op::Nop
            | Op::Imul { .. }
            | Op::BitScan { .. }
            | Op::MulDiv { .. }
            | Op::DoubleShift { .. }
            | Op::Bit { .. }
            | Op::Stack(
                StackOp::Pushad { .. }
                | StackOp::Popad { .. }
                | StackOp::Pushf { .. }
                | StackOp::Popf { .. },
            )
            | Op::Trap(_)
            | Op::Into
            | Op::Cpuid
            | Op::Rdtsc
            | Op::Selector(SelectorMove::Store { .. } | SelectorMove::Load { .. })
            | Op::Call { .. }
            | Op::Jmp { .. }
            | Op::Jcc { .. }
            | Op::Loop { .. }
            | Op::Ret { .. } => return self.register_ops(op),
        }
        true
    }
}

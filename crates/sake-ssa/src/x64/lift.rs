//! 64 ビットの x86 の持ち上げ: 命令の列 (sake-x64 の解読) から一つのブロックを作る。
//!
//! 持ち上げない命令の前でブロックを終える ([`Stop`])。その命令は参照実行器が実行する。

use alloc::vec::Vec;

use sake_cpu::exec::BlockLimit;
use sake_isa::{Addr64, Bus, Gate};
use sake_x64::exec::fetch_decode;
use sake_x64::alu::Shift;
use sake_x64::inst::{Inst, Op, Target};
use sake_x64::{Bank, Reg, Width, XmmReg, canonical};

use crate::build::Builder;
use crate::exact::{Rounding, Settled};
use crate::flags::Status;
use crate::lift::{Outline, Reach, fork, outlined, walk};
use crate::ir::{Lazy, LazyOp, Node, Step, Stop, Value, V128};

use super::exec::Exec;
use super::sse::lifted;
use super::{Block, Input, State, X64};

/// 作っている途中のブロック。
struct Lifter {
    b: Builder<X64>,
    now: Bank<Value>,
    flags: Value,
    fs: Value,
    gs: Value,
    /// MXCSR (ブロックは変えない)。
    mxcsr: Value,
    /// XMM (番号の順)。
    xmm: [V128; 16],
    /// 浮動小数点の、確かめた事。
    settled: Settled,
    steps: Vec<Step<X64>>,
    /// 今の RFLAGS を遅延した形でも表せるなら、その形。
    lazy: Option<Lazy<LazyOp<Width>>>,
}

/// 直接の分岐・呼び出しの区切り。
///
/// # 契約
/// - 後: 飛び先 `target` が正準でなければ Before(Unlifted) (分岐の例外は参照実行器が起こす)、正準なら Last
///
/// 篩型で絞らない: 番地はどの値でも
#[flux_rs::spec(fn(u64) -> Reach)]
const fn toward(target: u64) -> Reach {
    if canonical(target) { Reach::Last } else { Reach::Before(Stop::Unlifted) }
}

/// 命令 `op` が、作りかけのブロックに入るか。持ち上げと、翻訳する前に参照実行器で走らせる区切り (sake-wasm) が同じ答えを使う。
///
/// # 契約
/// - 後: 持ち上げない命令 (直接の分岐先が正準でない分岐を含む) なら Before(Unlifted)、他の分岐・呼び出し・復帰なら Last、それ以外は Inside @test(the_x64_reach_is_where_the_lifter_ends)
#[must_use]
pub const fn reach(op: Op) -> Reach {
    match op {
        Op::Call { target: Target::Direct(target) } | Op::Jmp { target: Target::Direct(target) } | Op::Jcc { target, .. } | Op::Loop { target, .. } => toward(target),
        Op::Call { target: Target::Indirect(_) } | Op::Jmp { target: Target::Indirect(_) } | Op::Ret { .. } => Reach::Last,
        Op::Shift { op: Shift::Rcl | Shift::Rcr, .. }
        | Op::DoubleShift { width: Width::W8 | Width::W16, .. }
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
        | Op::Rdtsc => Reach::Before(Stop::Unlifted),
        Op::Sse(op) => {
            if lifted(op) { Reach::Inside } else { Reach::Before(Stop::Unlifted) }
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
        | Op::Bswap { .. }
        | Op::Xadd { .. }
        | Op::Cmpxchg { .. }
        | Op::Setcc { .. }
        | Op::Cmov { .. }
        | Op::Push { .. }
        | Op::Pop { .. }
        | Op::Lahf
        | Op::Sahf
        | Op::Flag(_)
        | Op::Extend { .. }
        | Op::SignSplit { .. }
        | Op::Xlat { .. }
        | Op::Leave { .. }
        | Op::Nop => Reach::Inside,
    }
}

impl Lifter {
    /// 命令 `inst` を足す。次の命令の番地が `next`。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令か、番号が 32 ビットに収まらなくなれば偽 (何も足さない)
    /// - 後: 命令の作用と、命令の後の statepoint を足す @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(&mut Self, Inst, u64) -> bool)]
    fn instruction(&mut self, inst: Inst, next: u64) -> bool {
        let mark = self.b.mark();
        let mut exec = Exec { b: &mut self.b, old: self.now, next: self.now, fs: self.fs, gs: self.gs, mxcsr: self.mxcsr, xmm: self.xmm, settled: &mut self.settled, rip: next, store: None, flags: Status::new(self.flags, self.lazy) };
        let rip = exec.execute(inst.op);
        let (after, xmm, (flags, lazy), store) = (exec.next, exec.xmm, exec.flags.finish(), exec.store);
        let Some((rip, first, end)) = self.b.close(mark, rip, store) else { return false };
        (self.now, self.xmm, self.flags, self.lazy) = (after, xmm, flags, lazy);
        self.steps.push(Step { first, end, after: State { regs: after.values(), flags, rip, xmm }, atomicity: inst.atomicity, lazy });
        true
    }
}

/// `start` から始まる一つのブロック。命令は `bus` から命令として読む。浮動小数点の計算は、不正確の印が `rounding` の仮定どおりのときに
/// 印を変えずに済むものだけがブロックの中で終わる。仮定が外れていても、終わった命令の答えは正しい。
///
/// # 契約
/// - 後: `start` からの命令の列を参照実行器と同じ意味のブロックにしたもの。分岐・呼び出し・復帰の後か、持ち上げない命令・解読できない命令・`gate` の入口・`limit` の命令の数の手前で終わる @test(x64_blocks_and_their_rewrites_match_the_reference)
/// - 変える: bus
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ空のブロック)
#[flux_rs::spec(fn<B>(&mut B, u64, Option<Gate<Addr64>>, BlockLimit, Rounding) -> Block)]
pub fn lift<B: Bus<Addr64>>(bus: &mut B, start: u64, gate: Option<Gate<Addr64>>, limit: BlockLimit, rounding: Rounding) -> Block {
    let mut b = Builder::<X64>::default();
    let regs = Reg::ALL.map(|reg| b.push(Node::Input(Input::Reg(reg))));
    let flags = b.push(Node::Input(Input::Flags));
    let fs = b.push(Node::Input(Input::FsBase));
    let gs = b.push(Node::Input(Input::GsBase));
    let mxcsr = b.push(Node::Input(Input::Mxcsr));
    let xmm = XmmReg::ALL.map(|xmm| V128(b.push(Node::Input(Input::Xmm(xmm)))));
    let mut lifter = Lifter { b, now: Bank::new(regs), flags, fs, gs, mxcsr, xmm, settled: Settled::new(rounding), steps: Vec::new(), lazy: None };
    let (end, stop) = walk(Addr64::new(start), gate, limit, |rip| {
        let inst = fetch_decode(bus, rip.get()).map_err(|_| Stop::Undecodable)?;
        let next = rip.get().wrapping_add(u64::from(inst.len));
        let last = match reach(inst.op) {
            Reach::Before(stop) => return Err(stop),
            Reach::Last => true,
            Reach::Inside => false,
        };
        if lifter.instruction(inst, next) { Ok((Addr64::new(next), last)) } else { Err(Stop::Unlifted) }
    });
    Block { start, end: end.get(), nodes: lifter.b.nodes, effects: lifter.b.effects, steps: lifter.steps, stop }
}

/// `start` からのブロックの外形。引数は [`lift`] と同じ (不正確の印の仮定は外形を変えない)。
///
/// # 契約
/// - 後: 同じ引数の lift のブロックと、先頭・終わり・命令の数が等しく、targets はその最後の RIP が取りうる番地の全てを含む (間接の分岐と復帰なら空) @test(a_wide_outline_agrees_with_the_lifted_block)
/// - 変える: bus
///
/// 篩型で絞らない: 番地はどの値でも
#[flux_rs::spec(fn<B>(&mut B, Addr64, Option<Gate<Addr64>>, BlockLimit) -> Outline<Addr64>)]
pub fn outline<B: Bus<Addr64>>(bus: &mut B, start: Addr64, gate: Option<Gate<Addr64>>, limit: BlockLimit) -> Outline<Addr64> {
    outlined(start, gate, limit, |rip| {
        let inst = fetch_decode(bus, rip.get()).map_err(|_| Stop::Undecodable)?;
        let next = rip.wrapping_add(u64::from(inst.len));
        let targets = match (reach(inst.op), inst.op) {
            (Reach::Before(stop), _) => return Err(stop),
            (Reach::Inside, _) => None,
            (Reach::Last, Op::Jmp { target: Target::Direct(to) } | Op::Call { target: Target::Direct(to) }) => Some([Some(Addr64::new(to)), None]),
            (Reach::Last, Op::Jcc { target, .. } | Op::Loop { target, .. }) => Some(fork(Addr64::new(target), next)),
            (Reach::Last, _) => Some([None; 2]),
        };
        Ok((next, targets))
    })
}

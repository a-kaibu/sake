//! Arm64: SVC の X8 の番号と、X0 から X5 の引数。答えは X0 に戻る。SVC の中の番号は見ない。

use sake_linux_core::ptrace::arm_hardware::ArmHardware;
use crate::machine::TRAPPED_HARDWARE;
use sake_linux_core::cpuinfo::{ARM_FEATURES, Processor};
use sake_linux_core::signals::frame_a64::{self, Fault, Level, Touch};
use sake_linux_core::userns::Ids;
use kome::{Access, ThreadId};
use sake_core::end::Broken;
use sake_core::host::{Clock, Work};
use sake_mem::mem::wanted;
use sake_core::exec::WideExecutor;
use sake_arm64::exec::{COUNTER_HZ, Exit, Trap};
use sake_arm64::{Cpu, Gpr, Index, Size};
use sake_cpu::alu::low32;
use sake_num::{Absent, OrAbsent as _};
use sake_process::space::{Ran, Why};

use crate::abi::Abi;
use crate::calls::Request;
use crate::end::{End, Signal, Unsupported, state as broken};
use crate::machine::{Beginning, Debuggee, Delivered, Machine, Resumed, Return, Stop};
use crate::mman::{Failure, ProcessMemory};
use crate::signals::{Caught, Cause};

mod debugger;
mod delivery;
mod seen;
mod watching;
mod simd;

/// CPU の機能の語 (AT_HWCAP): 浮動小数点 (FP)、SIMD (ASIMD)、AES、PMULL、SHA1、SHA2、CRC32、一命令の原子的な読み書き (ATOMICS)。
const FEATURES: u64 = 1 | 1 << 1 | 1 << 3 | 1 << 4 | 1 << 5 | 1 << 6 | 1 << 7 | 1 << 8;
/// 1 秒のナノ秒。時計の刻みも同じ細かさなので、ホストの時計の値がそのまま答えになる。
const SECOND: u64 = 1_000_000_000;
// (呼び名の無い機能を名乗ると、`cpuinfo` から落ちる)
const _: () = assert!(FEATURES >> ARM_FEATURES.len() == 0);
const _: () = assert!(COUNTER_HZ == SECOND);
/// システムレジスタを読む命令 (MRS) のうち、CPU の識別と機能のレジスタ (op0 = 3、op1 = 0、CRn = 0) を読むもの。
const IDENTIFICATION: (u32, u32) = (0xFFFF_F000, 0xD538_0000);

/// 一つのスレッドの CPU と、最後の失敗のうちシグナルの枠に載るもの、`ptrace` に見える呼び出しの状態。
#[derive(Clone, Debug)]
pub struct State {
    cpu: Cpu,
    /// sigcontext の fault_address と、症候の記録。
    fault: Fault,
    /// 直前の例外の si_code。
    code: u32,
    /// 直前の例外の si_addr。
    at: u64,
    /// `ptrace` に見える呼び出しの状態。
    trace: seen::Seen,
    /// 追う側の置いたハードウェアのブレークポイントと監視点。
    hardware: ArmHardware,
}

/// Arm64 の CPU を動かす実行器 `X`。
#[derive(Debug)]
pub struct Arm64<'a, X> {
    executor: &'a mut X,
}

impl<X: WideExecutor<Cpu, Exit = Exit>> Arm64<'_, X> {
    /// 実行器 `executor` で動かす CPU。
    ///
    /// # 契約
    /// - 後: `executor` は動かすまで変わらない @test(sake-linux::arm64 arm64::programs_end_like_linux)
    pub const fn new(executor: &mut X) -> Arm64<'_, X> {
        Arm64 { executor }
    }
}

/// CPU の例外の意味。例外の番地と si_code を `state` に覚える。
///
/// # 契約
/// - 拒む: カーネルが代わりに答える、CPU の識別と機能のレジスタを読む命令なら `Unsupported::Instruction`
/// - 後: Linux が利用者のプロセスに送るシグナル。未定義の命令は失敗の番地と症候を消し、境の揃わない触れ方は置き替え、
///   BRK は変えない @test(sake-linux::arm64 arm64::programs_end_like_linux) @test(handlers_run_like_linux)
fn signal(state: &mut State, trap: Trap) -> Result<Signal, End> {
    let pc = state.cpu.pc;
    // (si_code の 1 は ILL_ILLOPC、TRAP_BRKPT、BUS_ADRALN)
    state.code = 1;
    state.at = pc;
    match trap {
        Trap::Undefined(word) => {
            let (mask, wanted) = IDENTIFICATION;
            if word & mask == wanted {
                return Err(End::Unsupported(Unsupported::Instruction { pc, bytes: word.to_le_bytes().to_vec() }));
            }
            state.fault = Fault::default();
            Ok(Signal::ILLEGAL_INSTRUCTION)
        }
        Trap::Breakpoint(_) => Ok(Signal::TRAP),
        Trap::PcAlignment => {
            state.fault = frame_a64::pc_alignment();
            Ok(Signal::BUS)
        }
        Trap::StackAlignment => {
            state.fault = frame_a64::sp_alignment();
            state.at = state.cpu.sp;
            Ok(Signal::BUS)
        }
        Trap::DataAlignment(at, access) => {
            state.fault = frame_a64::data_alignment(at.get(), access == sake_isa::Access::Write);
            state.at = at.get();
            Ok(Signal::BUS)
        }
    }
}

impl<X: WideExecutor<Cpu, Exit = Exit>> Machine for Arm64<'_, X> {
    const ABI: Abi = Abi::Arm64;
    const RESTART_CALL: u32 = 128;
    type Region = X::Region;
    type Cpu = State;

    fn begin(&mut self) -> X::Region {
        self.executor.start()
    }

    fn features(&self) -> u64 {
        FEATURES
    }

    fn processor(&self) -> Processor {
        Processor::Arm { features: FEATURES }
    }

    #[flux_rs::spec(fn(Beginning) -> Result<State, End>)]
    fn start(Beginning { entry, pointer }: Beginning) -> Result<State, End> {
        let mut cpu = Cpu::new(entry);
        cpu.sp = pointer;
        Ok(State { cpu, fault: Fault::default(), code: 0, at: 0, trace: seen::Seen::default(), hardware: ArmHardware::default() })
    }

    #[flux_rs::spec(fn(&mut State, u64) -> Result<(), End>)]
    fn set_pointer(state: &mut State, pointer: u64) -> Result<(), End> {
        state.cpu.sp = pointer;
        Ok(())
    }

    #[flux_rs::spec(fn(&mut State, &mut ProcessMemory<X::Region>, u64) -> Result<(), Failure>)]
    fn set_thread_local(state: &mut State, _: &mut ProcessMemory<'_, X::Region>, value: u64) -> Result<(), Failure> {
        state.cpu.tpidr = value;
        Ok(())
    }

    fn debuggee(state: &mut State) -> Option<&mut dyn Debuggee> {
        Some(state)
    }

    fn pc(state: &State) -> u64 {
        state.cpu.pc
    }

    #[flux_rs::spec(fn<H>(&mut Self, &mut State, &mut ProcessMemory<X::Region>, ThreadId, &mut H, u64) -> Result<(Stop, u64), End>)]
    fn turn<H: Clock>(&mut self, state: &mut State, memory: &mut ProcessMemory<'_, X::Region>, thread: ThreadId, host: &mut H, left: u64) -> Result<(Stop, u64), End> {
        let executor = &mut *self.executor;
        // (一命令ごとに止まるなら、一命令だけ進める)
        let left = state.trace.budget(left);
        let stepping = state.trace.stepping();
        let cpu = &mut state.cpu;
        let hardware = &state.hardware;
        let mut hit = None;
        let ran = memory.space.turn(thread, left, X::base, |memory, budget| {
            let (exit, steps) = if hardware.armed() {
                let watched = watching::run(cpu, memory, hardware, budget);
                hit = watched.hit;
                (watched.exit, watched.steps)
            } else {
                executor.advance(cpu, memory, budget).map_err(Broken::Executor)?
            };
            // (当たりの停止は、処理を待つ。監視点の当たりはメモリの失敗の形で出る)
            let why = if hit.is_some() { Why::Trap } else { why_ran(&exit, stepping) };
            Ok(Ran { exit, why, steps })
        })?;
        host.ran(Work::steps(ran.steps));
        state.trace.excepted();
        if let Some(at) = hit {
            (state.code, state.at) = (TRAPPED_HARDWARE, at);
            return Ok((Stop::Failed(Signal::TRAP), ran.steps));
        }
        let stop = match ran.exit {
            Exit::Budget => Stop::Budget,
            Exit::SupervisorCall(_) => {
                let [x0, x1, x2, x3, x4, x5, _, _, number] = cpu.first_nine();
                state.trace.called(low32(number), x0);
                Stop::Call(Request { number: low32(number), arguments: [x0, x1, x2, x3, x4, x5], pointer: cpu.sp, counter: cpu.pc })
            }
            Exit::Fault(at) => Stop::Fault { at: at.addr.get(), access: wanted(at.access) },
            Exit::Counter(rt) => {
                cpu.answer_counter(rt, host.now().nanos());
                Stop::Resume
            }
            // どの実行器も、書き換えた命令を次に実行するときに読み直す。
            Exit::InvalidateCode(_) => Stop::Resume,
            Exit::Trap(trap) => Stop::Failed(signal(state, trap)?),
            Exit::Gate(_) => return Err(broken("境界の無い実行が境界で止まった")),
        };
        // (呼び出しと失敗でない所で一命令を終えたら、その停止になる)
        let stop = match stop {
            Stop::Budget | Stop::Resume => state.stepped().map(Stop::Failed).absent(Absent::Omitted, stop),
            Stop::Call(_) | Stop::Fault { .. } | Stop::Failed(_) => stop,
        };
        Ok((stop, ran.steps))
    }

    #[flux_rs::spec(fn(&mut State, &mut ProcessMemory<X::Region>, &Request) -> Result<Option<u64>, Failure>)]
    fn own_call(_: &mut State, _: &mut ProcessMemory<'_, X::Region>, _: &Request) -> Result<Option<u64>, Failure> {
        Ok(None)
    }

    fn faulted(state: &mut State, memory: &mut ProcessMemory<'_, X::Region>, at: u64, access: Access) -> Result<(), End> {
        let (mapped, present) = memory.presence(at)?;
        let level = if present { Level::Refused } else { memory.table_level(at)? };
        let touch = match access {
            Access::Read => Touch::Read,
            Access::Write => Touch::Write,
            Access::Execute => Touch::Fetch,
        };
        state.fault = frame_a64::page(at, level, touch);
        // (SEGV_MAPERR は 1、SEGV_ACCERR は 2。ファイルの終わりより先の SIGBUS は BUS_ADRERR の 2)
        state.code = if mapped { 2 } else { 1 };
        state.at = at;
        Ok(())
    }

    fn deliver(state: &mut State, memory: &mut ProcessMemory<'_, X::Region>, caught: &Caught, cause: Option<Cause>, users: Ids) -> Result<Delivered, End> {
        delivery::enter(state, memory, caught, cause, users)
    }

    #[flux_rs::spec(fn(&mut State, u64))]
    fn answer(state: &mut State, value: u64) {
        state.cpu.set(Gpr::X(Index::RESULT), Size::X, value);
    }

    fn returning(number: u32) -> Option<Return> {
        // (rt_sigreturn)
        if number == 139 { Some(Return::Detailed) } else { None }
    }

    fn resumed(state: &mut State, memory: &mut ProcessMemory<'_, X::Region>, _: Return) -> Result<Resumed, End> {
        // (rt_sigreturn の後は、呼び出しの中に居ない)
        state.trace.excepted();
        delivery::leave(state, memory)
    }

    fn restart(state: &mut State) {
        // (`svc` は 4 バイトで、x0 と x8 はまだ引数と番号のまま)
        state.cpu.pc = state.cpu.pc.wrapping_sub(4);
    }

    fn returned(state: &mut State) {
        // 戻る命令 (ERET) が、排他の印を消す。
        state.cpu.reservation = None;
    }
}

/// 実行器の止まった理由の、スレッドの区切り。
const fn why_ran(exit: &Exit, stepping: bool) -> Why {
    match exit {
        // (一命令を終えた停止も、失敗と同じく処理してから戻る)
        Exit::Budget if stepping => Why::Trap,
        Exit::Budget => Why::Budget,
        Exit::Fault(_) => Why::Fault,
        Exit::Gate(_) | Exit::Trap(_) | Exit::SupervisorCall(_) | Exit::Counter(_) | Exit::InvalidateCode(_) => Why::Trap,
    }
}

//! x86-64: `syscall` の RAX の番号と、RDI・RSI・RDX・R10・R8・R9 の引数。答えは RAX に戻る。
//!
//! RCX と R11 は `syscall` の命令が戻り先とフラグで壊す (CPU の側が済ませる)。スレッドの局所の場所は FS の基底で、
//! `arch_prctl` か `clone` の引数で決める。

use kome::ThreadId;
use sake_linux_core::userns::Ids;
use sake_core::end::Broken;
use sake_core::exec::WideExecutor;
use sake_core::host::{Clock, Work};
use sake_cpu::alu::low32;
use sake_cpu::segment::Selectors;
use sake_cpu::segmented::SegReg;
use sake_linux_core::cpuinfo::Processor;
use sake_mem::mem::wanted;
use sake_num::{Absent, OrAbsent as _};
use sake_process::space::{Ran, Why};
use sake_x64::exec::cpuid::Subleaf;
use sake_x64::exec::{Exit, cpuid};
use sake_x64::{Cpu, Reg};
use sake_x64::inst::Trap;

use crate::abi::Abi;
use crate::calls::Request;
use crate::end::{End, Signal, Unsupported, state};
use crate::machine::{page_error, Debuggee, Delivered, Machine, Resumed, Return, Stop};
use crate::mman::{Failure, ProcessMemory};
use crate::signals::{Caught, Cause};
use crate::machine::watching;
use sake_linux_core::ptrace::hardware::{Hardware, Hits};

mod arch;
mod debugger;
mod delivery;
mod far;
pub(crate) mod vsyscall;
mod exception;
mod segment;
mod system;

use self::exception::{Exception, recorded, signal};

/// CPUID の番号 1 (機能の語は EDX)。
const FEATURE_LEAF: u32 = 1;
/// CPUID の拡張の機能の番号。
const EXTENDED_LEAF: u32 = 0x8000_0001;
/// CPUID の拡張の機能の表の番号。
const STRUCTURED_LEAF: u32 = 7;
/// CPUID の番号 0x80000002 から 0x80000004 の、CPU の名前。
const NAME_LEAVES: [u32; 3] = [0x8000_0002, 0x8000_0003, 0x8000_0004];
/// rt_sigreturn の番号。
const RT_SIGRETURN: u32 = 15;
/// プロセスの番地の上限 (4 段のページ表の TASK_SIZE_MAX)。
const TASK_END: u64 = 0x7FFF_FFFF_F000;
/// arch_prctl の番号。
const ARCH_PRCTL: u32 = 158;
/// RDTSC の長さ。
const TIME_STAMP_LEN: u64 = 2;
/// `syscall` の長さ。
const SYSCALL_LEN: u64 = 2;

/// x86-64 の CPU を動かす実行器 `X`。
#[derive(Debug)]
pub struct X64<'a, X> {
    executor: &'a mut X,
}

impl<X: WideExecutor<Cpu, Exit = Exit>> X64<'_, X> {
    /// 実行器 `executor` で動かす CPU。
    ///
    /// # 契約
    /// - 後: `executor` は動かすまで変わらない @test(sake-linux::native x86_64_programs_match_linux)
    pub const fn new(executor: &mut X) -> X64<'_, X> {
        X64 { executor }
    }
}

/// CPU の名前の欄。
fn name() -> [u8; 48] {
    let mut name = [0; 48];
    let words = NAME_LEAVES.iter().flat_map(|leaf| cpuid::leaf(*leaf, Subleaf(0)));
    name.as_chunks_mut::<4>().0.iter_mut().zip(words).for_each(|(bytes, word)| *bytes = word.to_le_bytes());
    name
}

/// 一つのスレッドの CPU と、カーネルが覚える例外の記録。
#[derive(Clone, Debug)]
pub struct State {
    cpu: Cpu,
    exception: Exception,
    /// 今いる呼び出しの番号 (`orig_rax`)。呼び出しの外は [`debugger::NO_CALL`]。
    original: u64,
    /// TF を追う側が立てた。
    stepping: bool,
    /// 追う側の置いたハードウェアのブレークポイントと監視点。
    hardware: Hardware,
}

impl<X: WideExecutor<Cpu, Exit = Exit>> Machine for X64<'_, X> {
    const ABI: Abi = Abi::X64;
    const RESTART_CALL: u32 = debugger::RESTART_SYSCALL;
    type Region = X::Region;
    type Cpu = State;

    fn begin(&mut self) -> X::Region {
        self.executor.start()
    }

    fn features(&self) -> u64 {
        let [.., features] = cpuid::leaf(FEATURE_LEAF, Subleaf(0));
        features.into()
    }

    fn processor(&self) -> Processor {
        Processor::X64 { maker: cpuid::leaf(0, Subleaf(0)), version: cpuid::leaf(FEATURE_LEAF, Subleaf(0)), extended: cpuid::leaf(EXTENDED_LEAF, Subleaf(0)), structured: cpuid::leaf(STRUCTURED_LEAF, Subleaf(0)), name: name() }
    }

    #[flux_rs::spec(fn(u64, u64) -> Result<State, End>)]
    fn start(entry: u64, pointer: u64) -> Result<State, End> {
        let mut cpu = Cpu::new(entry);
        cpu.selectors = Selectors::LONG_LINUX;
        cpu.set_reg(Reg::Rsp, pointer);
        Ok(State { cpu, exception: Exception::default(), original: debugger::NO_CALL, stepping: false, hardware: Hardware::default() })
    }

    #[flux_rs::spec(fn(&mut State, u64) -> Result<(), End>)]
    fn set_pointer(registers: &mut State, pointer: u64) -> Result<(), End> {
        registers.cpu.set_reg(Reg::Rsp, pointer);
        Ok(())
    }

    #[flux_rs::spec(fn(&mut State, &mut ProcessMemory<X::Region>, u64) -> Result<(), Failure>)]
    fn set_thread_local(registers: &mut State, _: &mut ProcessMemory<'_, X::Region>, value: u64) -> Result<(), Failure> {
        registers.cpu.set_segment_base(SegReg::Fs, arch::base(value)?);
        Ok(())
    }

    fn pc(registers: &State) -> u64 {
        registers.cpu.rip
    }

    #[flux_rs::spec(fn<H>(&mut Self, &mut State, &mut ProcessMemory<X::Region>, ThreadId, &mut H, u64) -> Result<(Stop, u64), End>)]
    fn turn<H: Clock>(&mut self, registers: &mut State, memory: &mut ProcessMemory<'_, X::Region>, thread: ThreadId, host: &mut H, left: u64) -> Result<(Stop, u64), End> {
        let (executor, State { cpu, exception, original, stepping, hardware }) = (&mut *self.executor, registers);
        // (命令を実行した後は、呼び出しの外)
        *original = debugger::NO_CALL;
        let mut far = None;
        let mut hits = Hits::default();
        let ran = memory.space.turn(thread, left, X::base, |memory, budget| {
            let (exit, steps) = if hardware.armed() {
                let watched = watching::run(cpu, memory, hardware, budget);
                hits = watched.hits;
                (watched.exit, watched.steps)
            } else {
                executor.advance(cpu, memory, budget).map_err(Broken::Executor)?
            };
            let (exit, outcome) = far::settle(cpu, memory, exit);
            far = outcome;
            // (当たりの停止は、処理を待つ)
            let why = match exit {
                _ if !hits.is_empty() => Why::Trap,
                Exit::Budget => Why::Budget,
                Exit::Fault(_) => Why::Fault,
                Exit::Gate(_) | Exit::Trap(_) | Exit::Syscall | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) | Exit::System(_) | Exit::Far(_) => Why::Trap,
            };
            Ok(Ran { exit, why, steps })
        })?;
        host.ran(Work::steps(ran.steps));
        if let Some(stop) = debugger::trapped(cpu, hardware, exception, (&ran.exit, hits)) {
            return Ok((stop, ran.steps));
        }
        let stop = match ran.exit {
            Exit::Budget => Stop::Budget,
            Exit::Syscall => Stop::Call(Request {
                // (カーネルは番号を int で受けるので、下の 32 ビットだけを見る)
                number: {
                    *original = cpu.reg(Reg::Rax);
                    low32(*original)
                },
                arguments: [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9].map(|reg| cpu.reg(reg)),
                pointer: cpu.reg(Reg::Rsp),
                counter: cpu.rip,
            }),
            Exit::Fault(at) if at.access == sake_isa::Access::Execute && at.addr.get().wrapping_sub(vsyscall::PAGE) < vsyscall::LEN => vsyscall::enter(cpu, memory, exception, TASK_END)?,
            Exit::Fault(at) => Stop::Fault { at: at.addr.get(), access: wanted(at.access) },
            Exit::TimeStamp => {
                let now = host.now().nanos();
                cpu.set_reg(Reg::Rax, now & 0xFFFF_FFFF);
                cpu.set_reg(Reg::Rdx, now >> 32);
                cpu.rip = cpu.rip.wrapping_add(TIME_STAMP_LEN);
                // (追う側の一命令ごとの実行は、代わりに済ませた命令の後でも止まる)
                if *stepping {
                    *exception = recorded(cpu, Trap::SingleStep, *exception);
                    Stop::Failed(Signal::TRAP)
                } else {
                    Stop::Resume
                }
            }
            Exit::LoadSegment(load) => segment::finish(cpu, load, exception),
            Exit::Far(_) => far::finish(cpu, far, exception)?,
            Exit::System(request) => system::finish(cpu, memory, request, exception)?,
            Exit::Trap(trap) => {
                let failed = signal(trap, cpu.rip)?;
                *exception = recorded(cpu, trap, *exception);
                Stop::Failed(failed)
            }
            Exit::Unsupported(unsupported) => {
                let bytes = unsupported.bytes.get(..usize::from(unsupported.len)).absent(Absent::PastEnd, &unsupported.bytes).to_vec();
                return Err(End::Unsupported(Unsupported::Instruction { pc: unsupported.rip, bytes }));
            }
            Exit::Gate(_) => return Err(state("境界の無い実行が境界で止まった")),
        };
        Ok((stop, ran.steps))
    }

    #[flux_rs::spec(fn(&mut State, &mut ProcessMemory<X::Region>, &Request) -> Result<Option<u64>, Failure>)]
    fn own_call(registers: &mut State, memory: &mut ProcessMemory<'_, X::Region>, request: &Request) -> Result<Option<u64>, Failure> {
        let [code, at, ..] = request.arguments;
        match request.number {
            ARCH_PRCTL => arch::prctl(&mut registers.cpu, memory, low32(code), at).map(Some),
            _ => Ok(None),
        }
    }

    #[flux_rs::spec(fn(&mut State, u64))]
    fn answer(registers: &mut State, value: u64) {
        registers.cpu.set_reg(Reg::Rax, value);
    }

    fn faulted(registers: &mut State, memory: &mut ProcessMemory<'_, X::Region>, at: u64, access: kome::Access) -> Result<(), End> {
        let (mapped, present) = memory.presence(at)?;
        // (プロセスの番地の上は、在るページと同じ)
        let error = u64::from(page_error(present || at >= TASK_END, access));
        registers.exception = exception::Exception { trap: 14, error, address: at, code: if mapped { 2 } else { 1 }, at, faulting: true };
        Ok(())
    }

    fn deliver(registers: &mut State, memory: &mut ProcessMemory<'_, X::Region>, caught: &Caught, cause: Option<Cause>, users: Ids) -> Result<Delivered, End> {
        delivery::enter(registers, memory, caught, cause, users)
    }

    fn returning(number: u32) -> Option<Return> {
        (number == RT_SIGRETURN).then_some(Return::Detailed)
    }

    fn resumed(registers: &mut State, memory: &mut ProcessMemory<'_, X::Region>, form: Return) -> Result<Resumed, End> {
        match form {
            Return::Detailed => delivery::leave(registers, memory),
            Return::Plain => Err(state("x86-64 に sigreturn は無い")),
        }
    }

    fn restart(registers: &mut State) {
        // (RAX はまだ番号のまま。RCX と R11 はもう一度の `syscall` が書き直す)
        registers.cpu.rip = registers.cpu.rip.wrapping_sub(SYSCALL_LEN);
    }

    fn returned(_: &mut State) {}

    fn debuggee(registers: &mut State) -> Option<&mut dyn Debuggee> {
        Some(registers)
    }
}

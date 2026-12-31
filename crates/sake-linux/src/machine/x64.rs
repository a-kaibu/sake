//! x86-64: `syscall` の RAX の番号と、RDI・RSI・RDX・R10・R8・R9 の引数。答えは RAX に戻る。
//!
//! RCX と R11 は `syscall` の命令が戻り先とフラグで壊す (CPU の側が済ませる)。スレッドの局所の場所は FS の基底で、
//! `arch_prctl` か `clone` の引数で決める。

use kome::ThreadId;
use sake_core::end::Broken;
use sake_core::exec::WideExecutor;
use sake_core::host::{Clock, Work};
use sake_cpu::alu::low32;
use sake_linux_core::cpuinfo::Processor;
use sake_mem::mem::wanted;
use sake_num::{Absent, OrAbsent as _};
use sake_process::space::{Ran, Why};
use sake_x64::exec::{Exit, cpuid};
use sake_x64::inst::Trap;
use sake_x64::{Cpu, Reg};

use crate::abi::Abi;
use crate::calls::Request;
use crate::end::{End, Signal, Unsupported, state};
use crate::machine::{Debuggee, Machine, Resumed, Return, Stop};
use crate::mman::{Failure, ProcessMemory};

mod arch;

/// CPUID の番号 1 (機能の語は EDX)。
const FEATURE_LEAF: u32 = 1;
/// CPUID の拡張の機能の番号。
const EXTENDED_LEAF: u32 = 0x8000_0001;
/// CPUID の番号 0x80000002 から 0x80000004 の、CPU の名前。
const NAME_LEAVES: [u32; 3] = [0x8000_0002, 0x8000_0003, 0x8000_0004];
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
    let words = NAME_LEAVES.iter().flat_map(|leaf| cpuid::leaf(*leaf));
    name.as_chunks_mut::<4>().0.iter_mut().zip(words).for_each(|(bytes, word)| *bytes = word.to_le_bytes());
    name
}

/// CPU の例外の意味。
///
/// # 契約
/// - 拒む: 64 ビットのプロセスの `int 0x80` (32 ビットの呼び出し) なら `Unsupported::Instruction`
/// - 後: Linux が利用者のプロセスに送るシグナル @test(sake-linux::native x86_64_programs_match_linux)
fn signal(trap: Trap, pc: u64) -> Result<Signal, End> {
    Ok(match trap {
        Trap::DivideError(_) | Trap::FloatError(_) | Trap::SimdError(_) => Signal::FLOATING_POINT,
        Trap::InvalidOpcode => Signal::ILLEGAL_INSTRUCTION,
        Trap::Stack => Signal::BUS,
        Trap::Breakpoint | Trap::SingleStep | Trap::Interrupt(3) => Signal::TRAP,
        Trap::Interrupt(0x80) => return Err(End::Unsupported(Unsupported::Instruction { pc, bytes: vec![0xCD, 0x80] })),
        Trap::Privileged | Trap::TooLong | Trap::Interrupt(_) | Trap::Protection => Signal::SEGMENTATION,
    })
}

impl<X: WideExecutor<Cpu, Exit = Exit>> Machine for X64<'_, X> {
    const ABI: Abi = Abi::X64;
    type Region = X::Region;
    type Cpu = Cpu;

    fn begin(&mut self) -> X::Region {
        self.executor.start()
    }

    fn features(&self) -> u64 {
        let [.., features] = cpuid::leaf(FEATURE_LEAF);
        features.into()
    }

    fn processor(&self) -> Processor {
        Processor::X64 { maker: cpuid::leaf(0), version: cpuid::leaf(FEATURE_LEAF), extended: cpuid::leaf(EXTENDED_LEAF), name: name() }
    }

    #[flux_rs::spec(fn(u64, u64) -> Result<Cpu, End>)]
    fn start(entry: u64, pointer: u64) -> Result<Cpu, End> {
        let mut cpu = Cpu::new(entry);
        cpu.set_reg(Reg::Rsp, pointer);
        Ok(cpu)
    }

    #[flux_rs::spec(fn(&mut Cpu, u64) -> Result<(), End>)]
    fn set_pointer(cpu: &mut Cpu, pointer: u64) -> Result<(), End> {
        cpu.set_reg(Reg::Rsp, pointer);
        Ok(())
    }

    #[flux_rs::spec(fn(&mut Cpu, &mut ProcessMemory<X::Region>, u64) -> Result<(), Failure>)]
    fn set_thread_local(cpu: &mut Cpu, _: &mut ProcessMemory<'_, X::Region>, value: u64) -> Result<(), Failure> {
        cpu.fs_base = arch::base(value)?;
        Ok(())
    }

    fn pc(cpu: &Cpu) -> u64 {
        cpu.rip
    }

    #[flux_rs::spec(fn<H>(&mut Self, &mut Cpu, &mut ProcessMemory<X::Region>, ThreadId, &mut H, u64) -> Result<(Stop, u64), End>)]
    fn turn<H: Clock>(&mut self, cpu: &mut Cpu, memory: &mut ProcessMemory<'_, X::Region>, thread: ThreadId, host: &mut H, left: u64) -> Result<(Stop, u64), End> {
        let executor = &mut *self.executor;
        let ran = memory.space.turn(thread, left, X::base, |memory, budget| {
            let (exit, steps) = executor.advance(cpu, memory, budget).map_err(Broken::Executor)?;
            let why = match exit {
                Exit::Budget => Why::Budget,
                Exit::Fault(_) => Why::Fault,
                Exit::Gate(_) | Exit::Trap(_) | Exit::Syscall | Exit::Unsupported(_) | Exit::TimeStamp => Why::Trap,
            };
            Ok(Ran { exit, why, steps })
        })?;
        host.ran(Work::steps(ran.steps));
        let stop = match ran.exit {
            Exit::Budget => Stop::Budget,
            Exit::Syscall => Stop::Call(Request {
                // (カーネルは番号を int で受けるので、下の 32 ビットだけを見る)
                number: low32(cpu.reg(Reg::Rax)),
                arguments: [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9].map(|reg| cpu.reg(reg)),
                pointer: cpu.reg(Reg::Rsp),
            }),
            Exit::Fault(at) => Stop::Fault { at: at.addr.get(), access: wanted(at.access) },
            Exit::TimeStamp => {
                let now = host.now().nanos();
                cpu.set_reg(Reg::Rax, now & 0xFFFF_FFFF);
                cpu.set_reg(Reg::Rdx, now >> 32);
                cpu.rip = cpu.rip.wrapping_add(TIME_STAMP_LEN);
                Stop::Resume
            }
            Exit::Trap(trap) => Stop::Failed(signal(trap, cpu.rip)?),
            Exit::Unsupported(unsupported) => {
                let bytes = unsupported.bytes.get(..usize::from(unsupported.len)).absent(Absent::PastEnd, &unsupported.bytes).to_vec();
                return Err(End::Unsupported(Unsupported::Instruction { pc: unsupported.rip, bytes }));
            }
            Exit::Gate(_) => return Err(state("境界の無い実行が境界で止まった")),
        };
        Ok((stop, ran.steps))
    }

    #[flux_rs::spec(fn(&mut Cpu, &mut ProcessMemory<X::Region>, &Request) -> Result<Option<u64>, Failure>)]
    fn own_call(cpu: &mut Cpu, memory: &mut ProcessMemory<'_, X::Region>, request: &Request) -> Result<Option<u64>, Failure> {
        let [code, at, ..] = request.arguments;
        match request.number {
            ARCH_PRCTL => arch::prctl(cpu, memory, low32(code), at).map(Some),
            _ => Ok(None),
        }
    }

    #[flux_rs::spec(fn(&mut Cpu, u64))]
    fn answer(cpu: &mut Cpu, value: u64) {
        cpu.set_reg(Reg::Rax, value);
    }

    fn returning(_: u32) -> Option<Return> {
        None
    }

    fn resumed(_: &mut Self::Cpu, _: &mut ProcessMemory<'_, Self::Region>, _: Return) -> Result<Resumed, End> {
        Err(state("x86-64 に枠から戻る呼び出しは無い"))
    }

    fn restart(cpu: &mut Self::Cpu) {
        // (RAX はまだ番号のまま。RCX と R11 はもう一度の `syscall` が書き直す)
        cpu.rip = cpu.rip.wrapping_sub(SYSCALL_LEN);
    }

    fn returned(_: &mut Cpu) {}

    fn debuggee(_: &mut Cpu) -> Option<&mut dyn Debuggee> {
        None
    }
}

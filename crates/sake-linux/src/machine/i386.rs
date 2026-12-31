//! i386: `int 0x80` の EAX の番号と、EBX・ECX・EDX・ESI・EDI・EBP の引数。答えは EAX に戻る。

use sake_linux_core::userns::Ids;
use sake_num::{Absent, OrAbsent as _};
use sake_linux_core::cpuinfo::Processor;
use kome::ThreadId;
use sake_core::end::Broken;
use sake_core::host::{Clock, Work};
use sake_mem::mem::wanted;
use sake_core::exec::Executor;
use sake_cpu::alu::low32;
use sake_cpu::exec::{Exit, cpuid};
use sake_cpu::inst::Trap;
use sake_cpu::segment::Selectors;
use sake_cpu::{Cpu, Reg};
use sake_process::space::{Ran, Why};

use crate::abi::Abi;
use crate::calls::Request;
use crate::end::{Case, End, Signal, Unsupported, state};
use crate::errno::Errno;
use crate::machine::{Delivered, Machine, Restored, Resumed, Return, Stop};
use crate::mman::{Failure, ProcessMemory};
use crate::signals::{AltStack, Caught, Cause, Record};
use crate::segments::{RECORD, Refused, Reloaded, Segments, UserDesc};

/// システムコールの割り込みの番号 (`int 0x80`)。
const VECTOR: u8 = 0x80;
/// set_thread_area の番号。
const SET_THREAD_AREA: u32 = 243;
/// get_thread_area の番号。
const GET_THREAD_AREA: u32 = 244;
/// CPUID の番号 1 (機能の語は EDX)。
const FEATURE_LEAF: u32 = 1;
/// RDTSC の長さ。
const TIME_STAMP_LEN: u32 = 2;

mod delivery;
mod exception;
mod thread_area;

use self::delivery::{enter, narrow, read, reload};
use self::exception::{Exception, recorded, signal};
use self::thread_area::{get_thread_area, set_thread_area};
/// シグナルの枠。
mod frame;

/// sigreturn の番号。
const SIGRETURN: u32 = 119;
/// rt_sigreturn の番号。
const RT_SIGRETURN: u32 = 173;
/// カーネルが送ったことを示す si_code (SI_KERNEL)。
const FROM_KERNEL: u32 = 0x80;
/// 関数へ入るときに落とすフラグ (TF・DF・RF)。
const CLEARED_ON_ENTRY: u32 = 1 << 8 | 1 << 10 | 1 << 16;
/// 例外の命令をやり直すことを示すフラグ (RF)。
const RESUMING: u32 = 1 << 16;
/// 枠から戻すフラグ (CF・PF・AF・ZF・SF・TF・DF・OF・RF・AC)。
const RESTORED_FLAGS: u32 = 0x0005_0DD5;

/// i386 の CPU を動かす実行器 `X`。
#[derive(Debug)]
pub struct I386<'a, X> {
    executor: &'a mut X,
}

/// i386 の一つのスレッドの状態。
#[derive(Clone, Debug)]
pub struct State {
    cpu: Cpu,
    segments: Segments,
    exception: Exception,
}

impl<X: Executor> I386<'_, X> {
    /// 実行器 `executor` で動かす CPU。
    ///
    /// # 契約
    /// - 後: `executor` は動かすまで変わらない @test(thread_areas_match_linux)
    pub const fn new(executor: &mut X) -> I386<'_, X> {
        I386 { executor }
    }
}

impl<X: Executor> Machine for I386<'_, X> {
    const ABI: Abi = Abi::I386;
    type Region = X::Region;
    type Cpu = State;

    fn begin(&mut self) -> X::Region {
        self.executor.begin()
    }

    fn features(&self) -> u64 {
        let [.., features] = cpuid::leaf(FEATURE_LEAF);
        features.into()
    }

    fn processor(&self) -> Processor {
        // (ECX の機能を名乗るようになったら、`cpuinfo` の呼び名も要る)
        const _: () = assert!(cpuid::leaf(FEATURE_LEAF)[2] == 0);
        Processor::X86 { maker: cpuid::leaf(0), version: cpuid::leaf(FEATURE_LEAF), name: cpuid::NAME }
    }

    #[flux_rs::spec(fn(u64, u64) -> Result<State, End>)]
    fn start(entry: u64, pointer: u64) -> Result<State, End> {
        let mut cpu = Cpu::new(narrow(entry)?);
        cpu.set_reg(Reg::Esp, narrow(pointer)?);
        cpu.selectors = Selectors::LINUX;
        Ok(State { cpu, segments: Segments::default(), exception: Exception::default() })
    }

    #[flux_rs::spec(fn(&mut State, &mut ProcessMemory<X::Region>, u64) -> Result<(), Failure>)]
    fn set_thread_local(registers: &mut State, memory: &mut ProcessMemory<'_, X::Region>, value: u64) -> Result<(), Failure> {
        let mut bytes = [0; RECORD];
        if memory.copy_in(value, &mut bytes)? < RECORD {
            return Err(Errno::BadAddress.into());
        }
        let desc = UserDesc::read(&bytes);
        let entry = registers.segments.named(desc)?;
        match registers.segments.write(&mut registers.cpu, entry, desc)? {
            Reloaded::Whole => Ok(()),
            Reloaded::Partial => Err(Failure::Unsupported(Case::PartialSegment)),
        }
    }

    #[flux_rs::spec(fn(&mut State, u64) -> Result<(), End>)]
    fn set_pointer(registers: &mut State, pointer: u64) -> Result<(), End> {
        registers.cpu.set_reg(Reg::Esp, narrow(pointer)?);
        Ok(())
    }

    fn pc(registers: &State) -> u64 {
        registers.cpu.eip.into()
    }

    #[flux_rs::spec(fn<H>(&mut Self, &mut State, &mut ProcessMemory<X::Region>, ThreadId, &mut H, u64) -> Result<(Stop, u64), End>)]
    fn turn<H: Clock>(&mut self, registers: &mut State, memory: &mut ProcessMemory<'_, X::Region>, thread: ThreadId, host: &mut H, left: u64) -> Result<(Stop, u64), End> {
        let (executor, State { cpu, segments, exception }) = (&mut *self.executor, registers);
        let ran = memory.space.turn(thread, left, X::blocks, |memory, budget| {
            let ran = executor.run(cpu, memory, None, budget).map_err(Broken::Executor)?;
            let why = match ran.exit {
                Exit::Budget => Why::Budget,
                Exit::Fault(_) => Why::Fault,
                Exit::Gate(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) => Why::Trap,
            };
            Ok(Ran { exit: ran.exit, why, steps: ran.steps })
        })?;
        host.ran(Work::steps(ran.steps));
        let stop = match ran.exit {
            Exit::Budget => Stop::Budget,
            Exit::Trap(Trap::Interrupt(VECTOR)) => Stop::Call(Request {
                number: cpu.reg(Reg::Eax),
                arguments: [Reg::Ebx, Reg::Ecx, Reg::Edx, Reg::Esi, Reg::Edi, Reg::Ebp].map(|reg| cpu.reg(reg).into()),
                pointer: cpu.reg(Reg::Esp).into(),
            }),
            Exit::Fault(at) => Stop::Fault { at: at.addr.into(), access: wanted(at.access) },
            Exit::TimeStamp => {
                let [b0, b1, b2, b3, b4, b5, b6, b7] = host.now().nanos().to_le_bytes();
                cpu.set_reg(Reg::Eax, u32::from_le_bytes([b0, b1, b2, b3]));
                cpu.set_reg(Reg::Edx, u32::from_le_bytes([b4, b5, b6, b7]));
                cpu.eip = cpu.eip.wrapping_add(TIME_STAMP_LEN);
                Stop::Resume
            }
            Exit::LoadSegment(load) => match segments.resolve(load.register(), load.selector()) {
                Ok(base) => match cpu.load_segment(load, base) {
                    Some(trap) => {
                        *exception = recorded(cpu, trap, *exception);
                        Stop::Failed(signal(trap))
                    }
                    None => Stop::Resume,
                },
                Err(Refused::Protection) => {
                    *exception = Exception { trap: 13, error: u32::from(load.selector() & 0xFFFC), code: FROM_KERNEL, at: 0, faulting: true, ..*exception };
                    Stop::Failed(Signal::SEGMENTATION)
                }
                Err(Refused::Partial) => return Err(End::Unsupported(Unsupported::Segment { pc: cpu.eip.into(), selector: load.selector() })),
            },
            Exit::Trap(trap) => {
                *exception = recorded(cpu, trap, *exception);
                Stop::Failed(signal(trap))
            }
            Exit::Unsupported(unsupported) => {
                let bytes = unsupported.bytes.get(..usize::from(unsupported.len)).absent(Absent::PastEnd, &unsupported.bytes).to_vec();
                return Err(End::Unsupported(Unsupported::Instruction { pc: unsupported.eip.into(), bytes }));
            }
            Exit::Gate(_) => return Err(state("境界の無い実行が境界で止まった")),
        };
        Ok((stop, ran.steps))
    }

    #[flux_rs::spec(fn(&mut State, &mut ProcessMemory<X::Region>, &Request) -> Result<Option<u64>, Failure>)]
    fn own_call(registers: &mut State, memory: &mut ProcessMemory<'_, X::Region>, request: &Request) -> Result<Option<u64>, Failure> {
        let [at, ..] = request.arguments;
        match request.number {
            SET_THREAD_AREA => set_thread_area(&mut registers.cpu, &mut registers.segments, memory, at).map(Some),
            GET_THREAD_AREA => get_thread_area(&registers.segments, memory, at).map(Some),
            _ => Ok(None),
        }
    }

    #[flux_rs::spec(fn(&mut State, u64))]
    fn answer(registers: &mut State, value: u64) {
        registers.cpu.set_reg(Reg::Eax, low32(value));
    }

    fn faulted(registers: &mut State, memory: &mut ProcessMemory<'_, X::Region>, at: u64, access: kome::Access) -> Result<(), End> {
        let address = narrow(at)?;
        let (mapped, present) = memory.presence(at)?;
        let write = if access == kome::Access::Write { 2 } else { 0 };
        let fetch = if access == kome::Access::Execute { 0x10 } else { 0 };
        // (利用者の例外の印 4。在るページは 1)
        let error = 4 | write | fetch | u32::from(present);
        registers.exception = Exception { trap: 14, error, address, code: if mapped { 2 } else { 1 }, at: address, faulting: true };
        Ok(())
    }

    fn deliver(registers: &mut State, memory: &mut ProcessMemory<'_, X::Region>, caught: &Caught, cause: Option<Cause>, users: Ids) -> Result<Delivered, End> {
        // (戻る関数の無い動作は vDSO へ戻るが、vDSO は置かない)
        let Some(restorer) = caught.restorer else { return Ok(Delivered::Refused) };
        let entry = (narrow(caught.handler)?, narrow(restorer)?);
        Ok(if enter(registers, memory, caught, entry, (cause, users))? { Delivered::Entered } else { Delivered::Overflowed })
    }

    fn returning(number: u32) -> Option<Return> {
        match number {
            SIGRETURN => Some(Return::Plain),
            RT_SIGRETURN => Some(Return::Detailed),
            _ => None,
        }
    }

    fn resumed(registers: &mut State, memory: &mut ProcessMemory<'_, X::Region>, form: Return) -> Result<Resumed, End> {
        use frame::word;
        let pointer = registers.cpu.reg(Reg::Esp);
        // (戻る関数は、戻り先の番地 (と、sigreturn は番号の引数) を降ろした後で呼ぶ)
        let (context_at, mask_at, stack_at) = match form {
            Return::Plain => {
                let base = pointer.wrapping_sub(8);
                (base.wrapping_add(8), None, base)
            }
            Return::Detailed => {
                let (_, ucontext) = frame::Shape::Detailed.info_and_context(pointer.wrapping_sub(4));
                (ucontext.wrapping_add(20), Some(ucontext.wrapping_add(108)), ucontext.wrapping_add(8))
            }
        };
        let Some(bytes) = read(memory, context_at, frame::CONTEXT)? else { return Ok(Resumed::Broken) };
        let mut words = [0; frame::WORDS];
        for (word, four) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*four);
        }
        let blocked = match mask_at {
            Some(mask_at) => match read(memory, mask_at, 8)?.as_deref().and_then(<[u8]>::as_array) {
                Some(mask) => u64::from_le_bytes(*mask),
                None => return Ok(Resumed::Broken),
            },
            // (sigframe の上の 32 個のビットは、sigcontext の外にある)
            None => match read(memory, stack_at.wrapping_add(720), 4)?.as_deref().and_then(<[u8]>::as_array) {
                Some(high) => u64::from(words[word::OLD_MASK]) | u64::from(u32::from_le_bytes(*high)) << 32,
                None => return Ok(Resumed::Broken),
            },
        };
        let stack = match form {
            Return::Plain => None,
            Return::Detailed => match read(memory, stack_at, 12)? {
                Some(bytes) => AltStack::read(Abi::I386, &bytes),
                None => return Ok(Resumed::Broken),
            },
        };
        if !reload(registers, memory, &words)? {
            return Ok(Resumed::Broken);
        }
        let cpu = &mut registers.cpu;
        for (reg, value) in [(Reg::Edi, words[word::DI]), (Reg::Esi, words[word::SI]), (Reg::Ebp, words[word::BP]), (Reg::Esp, words[word::SP]), (Reg::Ebx, words[word::BX]), (Reg::Edx, words[word::DX]), (Reg::Ecx, words[word::CX]), (Reg::Eax, words[word::AX])] {
            cpu.set_reg(reg, value);
        }
        cpu.eip = words[word::IP];
        cpu.flags = cpu.flags.with(sake_cpu::Masked { mask: RESTORED_FLAGS & !RESUMING, value: words[word::FLAGS] });
        Ok(Resumed::Whole(Restored { blocked, stack, pointer: words[word::SP].into() }))
    }

    fn restart(registers: &mut State) {
        // (`int 0x80` は 2 バイトで、EAX はまだ番号のまま)
        registers.cpu.eip = registers.cpu.eip.wrapping_sub(2);
    }

    fn returned(registers: &mut State) {
        registers.cpu.selectors = registers.cpu.selectors.returned();
    }
}


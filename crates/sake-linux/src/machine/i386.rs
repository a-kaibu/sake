//! i386: `int 0x80` の EAX の番号と、EBX・ECX・EDX・ESI・EDI・EBP の引数。答えは EAX に戻る。

use sake_num::{Absent, OrAbsent as _};
use sake_linux_core::cpuinfo::Processor;
use kome::ThreadId;
use sake_core::end::Broken;
use sake_core::host::{Clock, Work};
use sake_mem::mem::wanted;
use sake_core::exec::Executor;
use sake_cpu::alu::low32;
use sake_cpu::context;
use sake_cpu::segmented::SegReg;
use sake_cpu::exec::{Exit, cpuid};
use sake_cpu::inst::Trap;
use sake_cpu::segment::Selectors;
use sake_cpu::{Cpu, Reg};
use sake_guestmem::region::Region;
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

/// 最後の例外の記録 (カーネルがスレッドに覚える番号・誤りの符号・番地と、siginfo の原因)。
#[derive(Clone, Copy, Debug, Default)]
struct Exception {
    trap: u32,
    error: u32,
    /// CR2。
    address: u32,
    /// si_code。
    code: u32,
    /// si_addr。
    at: u32,
    /// 枠のフラグに RF を立てる (失敗した命令をやり直せる種類の例外)。
    faulting: bool,
}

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

/// CPU の例外の意味。
///
/// # 契約
/// - 後: システムコールの割り込みでなければ、Linux が利用者のプロセスに送るシグナル。他の割り込みは、許されない命令と同じ @test(faults_end_with_the_same_signal_as_linux)
const fn signal(trap: Trap) -> Signal {
    match trap {
        Trap::DivideError(_) | Trap::FloatError(_) | Trap::SimdError(_) => Signal::FLOATING_POINT,
        Trap::InvalidOpcode => Signal::ILLEGAL_INSTRUCTION,
        Trap::Breakpoint | Trap::SingleStep | Trap::Interrupt(3) => Signal::TRAP,
        Trap::Privileged | Trap::TooLong | Trap::Overflow | Trap::Interrupt(_) | Trap::Protection => Signal::SEGMENTATION,
    }
}

/// CPU の例外 `trap` の記録。`cpu` は例外の後の状態。
///
/// # 契約
/// - 後: Linux が SIGFPE・SIGILL・SIGTRAP・SIGSEGV に付けるのと同じ番号と原因 @test(handlers_run_like_linux)
fn recorded(cpu: &Cpu, trap: Trap, before: Exception) -> Exception {
    let here = cpu.eip;
    // (番号, 誤りの符号, si_code, si_addr, 失敗した命令をやり直す種類か)
    let (number, error, code, at, faulting) = match trap {
        Trap::DivideError(_) => (0, 0, 1, here, true),
        Trap::InvalidOpcode => (6, 0, 2, here, true),
        Trap::Privileged | Trap::TooLong | Trap::Protection => (13, 0, FROM_KERNEL, 0, true),
        Trap::Breakpoint | Trap::Interrupt(3) => (3, 0, FROM_KERNEL, 0, false),
        Trap::Overflow | Trap::Interrupt(4) => (4, 0, FROM_KERNEL, 0, false),
        Trap::Interrupt(vector) => (13, u32::from(vector) << 3 | 2, FROM_KERNEL, 0, true),
        Trap::SingleStep => (1, 0, 2, here, false),
        Trap::FloatError(_) => (16, 0, float_code(u32::from(cpu.fpu.status()) & !u32::from(cpu.fpu.control())), here, true),
        Trap::SimdError(_) => (19, 0, float_code(cpu.sse.mxcsr() & !(cpu.sse.mxcsr() >> 7)), here, true),
    };
    Exception { trap: number, error, address: before.address, code, at, faulting }
}

/// 隠していない x87・SSE の例外 `pending` の si_code (FPE_FLT*)。
const fn float_code(pending: u32) -> u32 {
    if pending & 0x01 != 0 {
        7
    } else if pending & 0x04 != 0 {
        3
    } else if pending & 0x08 != 0 {
        4
    } else if pending & 0x12 != 0 {
        5
    } else {
        6
    }
}

/// `at` から `len` バイト読む。全部は読めなければ `None`。
fn read<R: Region>(memory: &mut ProcessMemory<'_, R>, at: u32, len: usize) -> Result<Option<Vec<u8>>, End> {
    let mut out = vec![0; len];
    Ok((memory.copy_in(at.into(), &mut out)? == len).then_some(out))
}

/// `at` に `data` を書く。全部書けたか。
fn write<R: Region>(memory: &mut ProcessMemory<'_, R>, at: u32, data: &[u8]) -> Result<bool, End> {
    Ok(memory.copy_out(at.into(), data)? == data.len())
}

/// sigcontext の語 (`fpstate` は x87・SSE の状態の番地)。
fn saved_context(registers: &State, blocked: u64, fpstate: u32) -> [u32; frame::WORDS] {
    use frame::word;
    let State { cpu, exception, .. } = registers;
    let mut out = [0; frame::WORDS];
    let flags = cpu.flags.bits() | if exception.faulting { RESUMING } else { 0 };
    for (at, value) in [
        (word::GS, u32::from(cpu.selectors.get(SegReg::Gs))),
        (word::FS, cpu.selectors.get(SegReg::Fs).into()),
        (word::ES, cpu.selectors.get(SegReg::Es).into()),
        (word::DS, cpu.selectors.get(SegReg::Ds).into()),
        (word::DI, cpu.reg(Reg::Edi)),
        (word::SI, cpu.reg(Reg::Esi)),
        (word::BP, cpu.reg(Reg::Ebp)),
        (word::SP, cpu.reg(Reg::Esp)),
        (word::BX, cpu.reg(Reg::Ebx)),
        (word::DX, cpu.reg(Reg::Edx)),
        (word::CX, cpu.reg(Reg::Ecx)),
        (word::AX, cpu.reg(Reg::Eax)),
        (word::TRAP, exception.trap),
        (word::ERROR, exception.error),
        (word::IP, cpu.eip),
        (word::CS, frame::CODE.into()),
        (word::FLAGS, flags),
        (word::SP_AT_SIGNAL, cpu.reg(Reg::Esp)),
        (word::SS, cpu.selectors.get(SegReg::Ss).into()),
        (word::STATE, fpstate),
        (word::OLD_MASK, low32(blocked)),
        (word::CR2, exception.address),
    ] {
        if let Some(slot) = out.get_mut(at) {
            *slot = value;
        }
    }
    out
}

/// 枠を置いて、CPU を関数の入口にする。枠を置けなければ偽。
#[flux_rs::spec(fn<R>(&mut State, &mut ProcessMemory<R>, &Caught, (u32, u32), Option<Cause>) -> Result<bool, End>)]
fn enter<R: Region>(registers: &mut State, memory: &mut ProcessMemory<'_, R>, caught: &Caught, (handler, restorer): (u32, u32), cause: Option<Cause>) -> Result<bool, End> {
    let shape = if caught.detailed { frame::Shape::Detailed } else { frame::Shape::Plain };
    let pointer = registers.cpu.reg(Reg::Esp);
    let Some(place) = frame::place(pointer, shape, caught.alternate, caught.stack) else { return Ok(false) };
    let exception = registers.exception;
    let (cause, faulting) = match cause {
        Some(cause) => (cause, false),
        None => (Cause::Fault { code: exception.code, address: exception.at.into() }, exception.faulting),
    };
    registers.exception.faulting = faulting;
    let context = saved_context(registers, caught.blocked, place.state);
    let written = frame::Frame { number: caught.number, restorer, cause, blocked: caught.blocked, stack: caught.stack, context };
    if !write(memory, place.state, &frame::state(&registers.cpu.fpu, &registers.cpu.sse))? {
        return Ok(false);
    }
    for (offset, bytes) in frame::body(shape, place.frame, written) {
        if !write(memory, place.frame.wrapping_add(offset), &bytes)? {
            return Ok(false);
        }
    }
    let (info, ucontext) = shape.info_and_context(place.frame);
    let cpu = &mut registers.cpu;
    for (reg, value) in [(Reg::Esp, place.frame), (Reg::Eax, caught.number.into()), (Reg::Edx, info), (Reg::Ecx, ucontext)] {
        cpu.set_reg(reg, value);
    }
    cpu.eip = handler;
    cpu.flags = cpu.flags.with(sake_cpu::Masked { mask: CLEARED_ON_ENTRY, value: 0 });
    cpu.selectors.set(SegReg::Ds, frame::DATA);
    cpu.selectors.set(SegReg::Es, frame::DATA);
    cpu.selectors.set(SegReg::Ss, frame::DATA);
    // (関数は、初めの x87 と SSE の状態で始まる)
    cpu.fpu = sake_cpu::fpu::Fpu::INIT;
    cpu.sse = sake_cpu::sse::Sse::INIT;
    registers.exception.faulting = false;
    Ok(true)
}

/// 枠の sigcontext `words` のセグメントと、x87・SSE の状態を戻す。戻せなければ偽。
#[flux_rs::spec(fn<R>(&mut State, &mut ProcessMemory<R>, &[u32; _]) -> Result<bool, End>)]
fn reload<R: Region>(registers: &mut State, memory: &mut ProcessMemory<'_, R>, words: &[u32; frame::WORDS]) -> Result<bool, End> {
    use frame::word;
    let selector = |value: u32| low32(u64::from(value)).to_le_bytes();
    let [code, ..] = selector(words[word::CS]);
    let code = u16::from(code) | 3;
    if code != frame::CODE {
        return Ok(false);
    }
    let State { cpu, segments, .. } = registers;
    for (sreg, value) in [(SegReg::Ss, words[word::SS]), (SegReg::Ds, words[word::DS]), (SegReg::Es, words[word::ES]), (SegReg::Fs, words[word::FS]), (SegReg::Gs, words[word::GS])] {
        let [low, high, ..] = selector(value);
        let mut wanted = u16::from_le_bytes([low, high]);
        if sreg == SegReg::Ss {
            wanted |= 3;
        }
        if wanted == cpu.selectors.get(sreg) {
            continue;
        }
        match segments.resolve(sreg, wanted) {
            Ok(base) => cpu.set_segment(sreg, wanted, base),
            Err(Refused::Partial) => return Err(End::Unsupported(Unsupported::Segment { pc: cpu.eip.into(), selector: wanted })),
            // (SS の誤りは戻れず、他は空のセレクタになる)
            Err(Refused::Protection) if sreg == SegReg::Ss => return Ok(false),
            Err(Refused::Protection) => cpu.set_segment(sreg, 0, 0),
        }
    }
    let state = words[word::STATE];
    if state == 0 {
        cpu.fpu = sake_cpu::fpu::Fpu::INIT;
        cpu.sse = sake_cpu::sse::Sse::INIT;
        return Ok(true);
    }
    let header = read(memory, state, context::SAVE_BYTES)?;
    let image = read(memory, state.wrapping_add(frame::HEADER), context::FX_BYTES)?;
    let (Some(header), Some(image)) = (header.as_deref().and_then(<[u8]>::as_array), image.as_deref().and_then(<[u8]>::as_array)) else { return Ok(false) };
    (cpu.fpu, cpu.sse) = frame::restored(header, image);
    Ok(true)
}

/// i386 の番地。
fn narrow(at: u64) -> Result<u32, End> {
    u32::try_from(at).map_err(|_| state("32 ビットに収まらない番地"))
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

    fn deliver(registers: &mut State, memory: &mut ProcessMemory<'_, X::Region>, caught: &Caught, cause: Option<Cause>) -> Result<Delivered, End> {
        // (戻る関数の無い動作は vDSO へ戻るが、vDSO は置かない)
        let Some(restorer) = caught.restorer else { return Ok(Delivered::Refused) };
        let entry = (narrow(caught.handler)?, narrow(restorer)?);
        Ok(if enter(registers, memory, caught, entry, cause)? { Delivered::Entered } else { Delivered::Overflowed })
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

/// set_thread_area(2)。
///
/// # 契約
/// - 拒む: 読めない番地か、選んだ番号を書けない番地なら EFAULT。記述子が正しくないか番号が範囲の外なら EINVAL、空きが無ければ ESRCH。読み直したセグメントが番地の全てを同じに読み書きできなければ扱わない使い方
/// - 後: `at` の user_desc の記述子を書く。番号が -1 なら空きを選んで `at` へ書く @test(thread_areas_match_linux)
/// - 失敗: 変えうる cpu, memory, segments — スタックを伸ばすか番号を書いた後で断り、記述子を書いた後で止まる
#[flux_rs::spec(fn<R>(&mut Cpu, &mut Segments, &mut ProcessMemory<R>, u64) -> Result<u64, Failure>)]
fn set_thread_area<R: Region>(cpu: &mut Cpu, segments: &mut Segments, memory: &mut ProcessMemory<'_, R>, at: u64) -> Result<u64, Failure> {
    let mut bytes = [0; RECORD];
    if memory.copy_in(at, &mut bytes)? < RECORD {
        return Err(Errno::BadAddress.into());
    }
    let desc = UserDesc::read(&bytes);
    let entry = segments.choose(desc)?;
    if entry != desc.entry && memory.copy_out(at, &entry.to_le_bytes())? < 4 {
        return Err(Errno::BadAddress.into());
    }
    match segments.write(cpu, entry, desc)? {
        Reloaded::Whole => Ok(0),
        Reloaded::Partial => Err(Failure::Unsupported(Case::PartialSegment)),
    }
}

/// get_thread_area(2)。
///
/// # 契約
/// - 拒む: 番号を読めないか答えを書けない番地なら EFAULT、番号が範囲の外なら EINVAL
/// - 後: `at` の番号の記述子を `at` へ書く @test(thread_areas_match_linux)
/// - 失敗: 変えうる memory — 前の部分を書いた後で断る
#[flux_rs::spec(fn<R>(&Segments, &mut ProcessMemory<R>, u64) -> Result<u64, Failure>)]
fn get_thread_area<R: Region>(segments: &Segments, memory: &mut ProcessMemory<'_, R>, at: u64) -> Result<u64, Failure> {
    let mut entry = [0; 4];
    if memory.copy_in(at, &mut entry)? < entry.len() {
        return Err(Errno::BadAddress.into());
    }
    let desc = segments.read(u32::from_le_bytes(entry))?;
    if memory.copy_out(at, &desc.bytes())? < RECORD { Err(Errno::BadAddress.into()) } else { Ok(0) }
}

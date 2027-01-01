//! シグナルの関数へ入る枠を作ることと、枠から戻すこと。

use sake_linux_core::userns::Ids;
use sake_cpu::alu::low32;
use sake_cpu::{context, Reg};
use sake_cpu::segmented::SegReg;
use sake_guestmem::region::Region;
use crate::end::{End, Unsupported, state};
use crate::mman::ProcessMemory;
use crate::signals::{AltStack, Caught, Cause, Record};
use crate::abi::Abi;
use crate::machine::{Restored, Resumed, Return};
use crate::segments::Refused;
use super::{State, debugger, frame, CLEARED_ON_ENTRY, RESTORED_FLAGS, RESUMING};

/// `at` から `len` バイト読む。全部は読めなければ `None`。
fn read<R: Region>(memory: &mut ProcessMemory<'_, R>, at: u32, len: usize) -> Result<Option<Vec<u8>>, End> {
    let mut out = vec![0; len];
    Ok((memory.copy_in(at.into(), &mut out)? == len).then_some(out))
}

/// `at` に `data` を書く。全部書けたか。
pub(super) fn write<R: Region>(memory: &mut ProcessMemory<'_, R>, at: u32, data: &[u8]) -> Result<bool, End> {
    Ok(memory.copy_out(at.into(), data)? == data.len())
}

/// sigcontext の語 (`fpstate` は x87・SSE の状態の番地)。
pub(super) fn saved_context(registers: &State, blocked: u64, fpstate: u32) -> [u32; frame::WORDS] {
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
#[flux_rs::spec(fn<R>(&mut State, &mut ProcessMemory<R>, &Caught, (u32, u32), (Option<Cause>, Ids)) -> Result<bool, End>)]
pub(super) fn enter<R: Region>(registers: &mut State, memory: &mut ProcessMemory<'_, R>, caught: &Caught, (handler, restorer): (u32, u32), (cause, users): (Option<Cause>, Ids)) -> Result<bool, End> {
    let shape = if caught.detailed { frame::Shape::Detailed } else { frame::Shape::Plain };
    let pointer = registers.cpu.reg(Reg::Esp);
    let Some(place) = frame::place(pointer, shape, caught.alternate, caught.stack) else { return Ok(false) };
    let exception = registers.exception;
    let (cause, faulting) = match cause {
        // (追う側が例外の siginfo を書き換えても、CPU の状態は例外のまま)
        Some(cause @ Cause::Rewritten { instruction: true, .. }) => (cause, exception.faulting),
        Some(cause) => (cause, false),
        None => (Cause::Fault { code: exception.code, address: exception.at.into() }, exception.faulting),
    };
    registers.exception.faulting = faulting;
    let context = saved_context(registers, caught.blocked, place.state);
    let written = frame::Frame { number: caught.number, restorer, cause, blocked: caught.blocked, stack: caught.stack, context, users };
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
pub(super) fn narrow(at: u64) -> Result<u32, End> {
    u32::try_from(at).map_err(|_| state("32 ビットに収まらない番地"))
}

/// `sigreturn` と `rt_sigreturn`: 枠に残した状態へ戻る。
pub(super) fn resumed<R: Region>(registers: &mut State, memory: &mut ProcessMemory<'_, R>, form: Return) -> Result<Resumed, End> {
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
    // (sigreturn の後は、呼び出しの外)
    registers.original = debugger::NO_CALL;
    Ok(Resumed::Whole(Restored { blocked, stack, pointer: words[word::SP].into() }))
}

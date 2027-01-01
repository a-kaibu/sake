//! シグナルの関数へ入る枠を作ることと、枠から戻すこと。

use sake_cpu::{Flags, Masked};
use sake_guestmem::region::Region;
use sake_linux_core::signals::frame64::{self, CODE, CONTEXT_AT, CONTEXT_LEN, Context, DATA, INFO_AT, Stacking, UserContext};
use sake_linux_core::userns::Ids;
use sake_x64::context::{self, FX_BYTES, WRITTEN};
use sake_x64::{Cpu, Reg};

use crate::abi::Abi;
use crate::end::{End, Unsupported};
use crate::machine::{Delivered, Restored, Resumed};
use crate::mman::ProcessMemory;
use crate::signals::{AltStack, Caught, Cause, Record as _};

use super::State;

/// 関数へ入るときに落とすフラグ (TF・DF・RF)。
const CLEARED_ON_ENTRY: u32 = 1 << 8 | 1 << 10 | 1 << 16;
/// 例外の命令をやり直すことを示すフラグ (RF)。
const RESUMING: u32 = 1 << 16;
/// rt_sigreturn が戻すフラグ (FIX_EFLAGS から RF を除く)。
const RESTORED_FLAGS: u32 = 0x0004_0DD5;
/// sigcontext の汎用レジスタの順 (RIP を除く)。
const GENERAL: [Reg; 16] = [Reg::R8, Reg::R9, Reg::R10, Reg::R11, Reg::R12, Reg::R13, Reg::R14, Reg::R15, Reg::Rdi, Reg::Rsi, Reg::Rbp, Reg::Rbx, Reg::Rdx, Reg::Rax, Reg::Rcx, Reg::Rsp];

/// `at` から `len` バイト読む。全部は読めなければ `None`。
fn read<R: Region>(memory: &mut ProcessMemory<'_, R>, at: u64, len: usize) -> Result<Option<Vec<u8>>, End> {
    let mut out = vec![0; len];
    Ok((memory.copy_in(at, &mut out)? == len).then_some(out))
}

/// `at` に `data` を書く。全部書けたか。
fn write<R: Region>(memory: &mut ProcessMemory<'_, R>, at: u64, data: &[u8]) -> Result<bool, End> {
    Ok(memory.copy_out(at, data)? == data.len())
}

/// x87 と SSE を初めの状態にする。
fn clear_math(cpu: &mut Cpu) -> Result<(), End> {
    let fresh = context::saved(&Cpu::new(0), true);
    context::restore(cpu, &fresh, true).map_err(|_| crate::end::state("初めの x87 と SSE の状態が読めない"))
}

/// sigcontext に書くもの。
fn saved_context(state: &State, math: u64) -> Context {
    let State { cpu, exception, .. } = state;
    let mut general = [0; frame64::GENERAL];
    for (slot, value) in general.iter_mut().zip(GENERAL.iter().map(|reg| cpu.reg(*reg)).chain([cpu.rip])) {
        *slot = value;
    }
    let flags = cpu.flags.bits() | if exception.faulting { RESUMING } else { 0 };
    Context { general, flags: flags.into(), code: CODE, stack_selector: DATA, error: exception.error, trap: exception.trap, address: exception.address, math }
}

/// 枠を置いて、CPU を関数の入口にする。枠を置けなければ `Overflowed`。
#[flux_rs::spec(fn<R>(&mut State, &mut ProcessMemory<R>, &Caught, Option<Cause>, Ids) -> Result<Delivered, End>)]
pub(super) fn enter<R: Region>(state: &mut State, memory: &mut ProcessMemory<'_, R>, caught: &Caught, cause: Option<Cause>, users: Ids) -> Result<Delivered, End> {
    // (x86-64 は戻る関数の無い動作を配らず、SIGSEGV にする)
    let Some(restorer) = caught.restorer else { return Ok(Delivered::Overflowed) };
    let stacking = Stacking { pointer: state.cpu.reg(Reg::Rsp), alternate: caught.alternate, stack: caught.stack };
    let Some(place) = stacking.place() else { return Ok(Delivered::Overflowed) };
    let exception = state.exception;
    let (cause, faulting) = match cause {
        // (追う側が例外の siginfo を書き換えても、CPU の状態は例外のまま)
        Some(cause @ Cause::Rewritten { instruction: true, .. }) => (cause, exception.faulting),
        Some(cause) => (cause, false),
        None => (Cause::Fault { code: exception.code, address: exception.at }, exception.faulting),
    };
    state.exception.faulting = faulting;
    let written = UserContext { context: saved_context(state, place.math), stack: stack_record(caught.stack), blocked: caught.blocked };
    let image = context::saved(&state.cpu, true);
    let math = image.get(..WRITTEN).map(|image| write(memory, place.math, image)).transpose()?;
    let fits = math == Some(true) && write(memory, place.frame, &restorer.to_le_bytes())? && write(memory, place.frame.wrapping_add(CONTEXT_AT), &written.bytes())?;
    let fits = fits && (!caught.detailed || write(memory, place.frame.wrapping_add(INFO_AT), &frame64::info(caught.number, cause, users))?);
    if !fits {
        return Ok(Delivered::Overflowed);
    }
    let cpu = &mut state.cpu;
    let entry = [
        (Reg::Rdi, u64::from(caught.number)),
        (Reg::Rax, 0),
        (Reg::Rsi, place.frame.wrapping_add(INFO_AT)),
        (Reg::Rdx, place.frame.wrapping_add(CONTEXT_AT)),
        (Reg::Rsp, place.frame),
    ];
    for (reg, value) in entry {
        cpu.set_reg(reg, value);
    }
    cpu.rip = caught.handler;
    cpu.flags = cpu.flags.with(Masked { mask: CLEARED_ON_ENTRY, value: 0 });
    clear_math(cpu)?;
    state.exception.faulting = false;
    Ok(Delivered::Entered)
}

/// 別のスタックの stack_t の並び。
fn stack_record(stack: AltStack) -> [u8; 24] {
    let mut out = [0; 24];
    for (slot, byte) in out.iter_mut().zip(stack.bytes(Abi::X64)) {
        *slot = byte;
    }
    out
}

/// 枠の中の x87・SSE の状態を戻す。戻せなければ偽。
#[flux_rs::spec(fn<R>(&mut State, &mut ProcessMemory<R>, u64) -> Result<bool, End>)]
fn reload_math<R: Region>(state: &mut State, memory: &mut ProcessMemory<'_, R>, at: u64) -> Result<bool, End> {
    if at == 0 {
        clear_math(&mut state.cpu)?;
        return Ok(true);
    }
    // (FXRSTOR は 16 の倍数でない番地で失敗する)
    if !at.is_multiple_of(16) {
        return Ok(false);
    }
    let Some(image) = read(memory, at, FX_BYTES)?.and_then(|bytes| bytes.first_chunk::<FX_BYTES>().copied()) else { return Ok(false) };
    Ok(context::restore(&mut state.cpu, &image, true).is_ok())
}

/// rt_sigreturn: 枠から、関数へ入る前の状態に戻す。
#[flux_rs::spec(fn<R>(&mut State, &mut ProcessMemory<R>) -> Result<Resumed, End>)]
pub(super) fn leave<R: Region>(state: &mut State, memory: &mut ProcessMemory<'_, R>) -> Result<Resumed, End> {
    // (戻る関数は、戻り先の番地を降ろした後で呼ぶ)
    let frame = state.cpu.reg(Reg::Rsp).wrapping_sub(8);
    let Some(bytes) = read(memory, frame.wrapping_add(CONTEXT_AT), CONTEXT_LEN)?.and_then(|bytes| bytes.first_chunk::<CONTEXT_LEN>().copied()) else { return Ok(Resumed::Broken) };
    let written = UserContext::read(&bytes);
    let context = written.context;
    match context.code | 3 {
        CODE => {}
        // (32 ビットのコードへ移る)
        0x23 => return Err(End::Unsupported(Unsupported::Segment { pc: state.cpu.rip, selector: context.code })),
        _ => return Ok(Resumed::Broken),
    }
    if context.stack_selector | 3 != DATA {
        return Ok(Resumed::Broken);
    }
    let Some(stack) = AltStack::read(Abi::X64, &written.stack) else { return Ok(Resumed::Broken) };
    if !reload_math(state, memory, context.math)? {
        return Ok(Resumed::Broken);
    }
    let cpu = &mut state.cpu;
    let mut general = context.general.into_iter();
    for (reg, value) in GENERAL.iter().zip(general.by_ref()) {
        cpu.set_reg(*reg, value);
    }
    for value in general {
        cpu.rip = value;
    }
    let restored = sake_cpu::alu::low32(context.flags);
    cpu.flags = Flags::with(cpu.flags, Masked { mask: RESTORED_FLAGS, value: restored });
    Ok(Resumed::Whole(Restored { blocked: written.blocked, stack: Some(stack), pointer: cpu.reg(Reg::Rsp) }))
}

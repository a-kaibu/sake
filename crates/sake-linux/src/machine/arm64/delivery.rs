//! シグナルの関数へ入る枠を作ることと、枠から戻すこと。

use sake_arm64::fp::{Control, Status};
use sake_arm64::{Gpr, Index, Nzcv, Size, Vreg};
use sake_guestmem::region::Region;
use sake_linux_core::signals::frame_a64::{self, CONTEXT_AT, Context, GENERAL, HEAD_LEN, Head, MACHINE_AT, MACHINE_LEN, Math, Parsed, RECORDS_AT, RECORDS_LEN, Records};
use sake_linux_core::signals::siginfo;

use crate::abi::Abi;
use crate::end::End;
use crate::machine::{Delivered, Restored, Resumed};
use crate::mman::ProcessMemory;
use crate::signals::{AltStack, Caught, Cause, Record as _};

use super::State;

/// `x` の番号 `number` のレジスタ。
fn x(number: u8) -> Option<Gpr> {
    Index::new(number).map(Gpr::X)
}

/// x0 から x30。
fn general() -> impl Iterator<Item = Gpr> {
    (0..=30).filter_map(x)
}

/// V0 から V31。
fn vector_registers() -> impl Iterator<Item = Vreg> {
    (0..32).map(Vreg::new)
}

/// `at` から `len` バイトまでの、読めた所。
fn read<R: Region>(memory: &mut ProcessMemory<'_, R>, at: u64, len: usize) -> Result<Vec<u8>, End> {
    let mut out = vec![0; len];
    let copied = memory.copy_in(at, &mut out)?;
    out.truncate(copied);
    Ok(out)
}

/// `at` に `data` を書く。全部書けたか。
fn write<R: Region>(memory: &mut ProcessMemory<'_, R>, at: u64, data: &[u8]) -> Result<bool, End> {
    Ok(memory.copy_out(at, data)? == data.len())
}

/// sigcontext に書くもの。
fn saved_context(state: &State) -> Context {
    let cpu = &state.cpu;
    let mut registers = [0; GENERAL];
    for (slot, register) in registers.iter_mut().zip(general()) {
        *slot = cpu.get(register);
    }
    Context { fault_address: state.fault.address, registers, sp: cpu.sp, pc: cpu.pc, pstate: cpu.nzcv.register() }
}

/// 記録の列に書くもの。
fn saved_records(state: &State) -> Records {
    let cpu = &state.cpu;
    let mut vectors = [0; 32];
    for (slot, register) in vectors.iter_mut().zip(vector_registers()) {
        *slot = cpu.vector(register);
    }
    // (FPSR と FPCR の書いて残るビットは、下の 32 ビットに収まる)
    let math = Math { status: sake_cpu::alu::low32(cpu.status.register()), control: sake_cpu::alu::low32(cpu.control.register()), vectors };
    Records { math, syndrome: state.fault.syndrome }
}

/// 別のスタックの stack_t の並び。
fn stack_record(stack: AltStack) -> [u8; 24] {
    let mut out = [0; 24];
    for (slot, byte) in out.iter_mut().zip(stack.bytes(Abi::Arm64)) {
        *slot = byte;
    }
    out
}

/// 枠を置いて、CPU を関数の入口にする。枠を置けなければ `Overflowed`。
#[flux_rs::spec(fn<R>(&mut State, &mut ProcessMemory<R>, &Caught, Option<Cause>) -> Result<Delivered, End>)]
pub(super) fn enter<R: Region>(state: &mut State, memory: &mut ProcessMemory<'_, R>, caught: &Caught, cause: Option<Cause>) -> Result<Delivered, End> {
    let cause = match cause {
        Some(cause) => cause,
        None => Cause::Fault { code: state.code, address: state.at },
    };
    let pointer = state.cpu.sp;
    let place = frame_a64::place(pointer, caught.alternate, caught.stack);
    // (戻り先の記録は、割り込んだ所の x29 と x30)
    let mut record = [0; 16];
    let linked = [29, 30].into_iter().filter_map(x).flat_map(|register| state.cpu.get(register).to_le_bytes());
    for (slot, byte) in record.iter_mut().zip(linked) {
        *slot = byte;
    }
    let head = Head { stack: stack_record(caught.stack), blocked: caught.blocked };
    let fits = write(memory, place.record, &record)?
        && write(memory, place.frame.wrapping_add(CONTEXT_AT), &head.bytes())?
        && write(memory, place.frame.wrapping_add(MACHINE_AT), &saved_context(state).bytes())?
        && write(memory, place.frame.wrapping_add(RECORDS_AT), &saved_records(state).bytes())?
        && (!caught.detailed || write(memory, place.frame, &siginfo::info(caught.number, cause))?);
    if !fits {
        return Ok(Delivered::Overflowed);
    }
    let restorer = match caught.restorer {
        Some(restorer) => restorer,
        None => memory.trampoline(),
    };
    let arguments = if caught.detailed { Some([(1, place.frame), (2, place.frame.wrapping_add(CONTEXT_AT))]) } else { None };
    let entry = [(0, u64::from(caught.number)), (29, place.record), (30, restorer)];
    let cpu = &mut state.cpu;
    for (number, value) in entry.into_iter().chain(arguments.into_iter().flatten()) {
        if let Some(register) = x(number) {
            cpu.set(register, Size::X, value);
        }
    }
    cpu.sp = place.frame;
    cpu.pc = caught.handler;
    cpu.reservation = None;
    Ok(Delivered::Entered)
}

/// 枠の記録の列の、浮動小数点のレジスタ。受け付けない並びは `None`。
fn saved_math<R: Region>(memory: &mut ProcessMemory<'_, R>, frame: u64) -> Result<Option<Math>, End> {
    let at = frame.wrapping_add(RECORDS_AT);
    let area = read(memory, at, RECORDS_LEN)?;
    match frame_a64::parse(&area, Some(at), None) {
        Some(Parsed::Done(math)) => Ok(Some(math)),
        Some(Parsed::Extended { at, len, math }) => {
            let more = read(memory, at, len)?;
            Ok(match frame_a64::parse(&more, None, math) {
                Some(Parsed::Done(math)) => Some(math),
                Some(Parsed::Extended { .. }) | None => None,
            })
        }
        None => Ok(None),
    }
}

/// rt_sigreturn: 枠から、関数へ入る前の状態に戻す。
#[flux_rs::spec(fn<R>(&mut State, &mut ProcessMemory<R>) -> Result<Resumed, End>)]
pub(super) fn leave<R: Region>(state: &mut State, memory: &mut ProcessMemory<'_, R>) -> Result<Resumed, End> {
    let frame = state.cpu.sp;
    if !frame.is_multiple_of(16) {
        return Ok(Resumed::Broken);
    }
    let head = read(memory, frame.wrapping_add(CONTEXT_AT), HEAD_LEN)?;
    let machine = read(memory, frame.wrapping_add(MACHINE_AT), MACHINE_LEN)?;
    let (Some(head), Some(machine)) = (head.first_chunk::<HEAD_LEN>(), machine.first_chunk::<MACHINE_LEN>()) else { return Ok(Resumed::Broken) };
    let (head, context) = (Head::read(head), Context::read(machine));
    let Some(math) = saved_math(memory, frame)? else { return Ok(Resumed::Broken) };
    let Some(stack) = AltStack::read(Abi::Arm64, &head.stack) else { return Ok(Resumed::Broken) };
    if !context.returnable() {
        return Ok(Resumed::Broken);
    }
    let cpu = &mut state.cpu;
    for (register, value) in general().zip(context.registers) {
        cpu.set(register, Size::X, value);
    }
    for (register, value) in vector_registers().zip(math.vectors) {
        cpu.set_vector(register, value);
    }
    cpu.sp = context.sp;
    cpu.pc = context.pc;
    cpu.nzcv = Nzcv::from_register(context.pstate);
    cpu.status = Status::from_register(math.status.into());
    cpu.control = Control::from_register(math.control.into());
    Ok(Resumed::Whole(Restored { blocked: head.blocked, stack: Some(stack), pointer: cpu.sp }))
}

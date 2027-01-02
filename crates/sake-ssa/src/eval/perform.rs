//! 効果を一つずつバスと CPU の状態に行う。

use super::x87;
use sake_cpu::alu::Update;
use sake_cpu::exec::Bus;
use sake_cpu::inst::Trap;
use sake_cpu::fpu::Fpu;
use sake_cpu::inst::sse::{Binary, Lanes as FloatLanes};
use sake_cpu::sse::Sse;
use sake_cpu::Cpu;
use crate::ir::{Effect, Float, Unit};
use crate::isa::X86;
use super::{BROKEN, Fault, Machine, Refused, bytes, quad};

/// x87 の状態: 命令の前の状態と、命令の中の x87 の作用が作った命令の後の状態 (命令の最後の作用の後で決まる)。
pub(super) struct X87State {
    /// 完了した命令の後の状態。
    pub(super) now: Fpu,
    /// この命令の x87 の作用が作った状態。
    pub(super) pending: Option<Fpu>,
    /// この命令の x87 の作用がメモリへ書いた番地とバイト数。
    pub(super) stored: Option<(u32, usize)>,
}

/// 作用を行う。読み出しなら読んだ値。
#[flux_rs::spec(fn<B>(&Machine<X86>, &Cpu, &mut B, &mut Sse, &mut X87State, &mut [u8; 16], Effect) -> Result<Result<u32, Fault>, Refused>)]
pub(super) fn perform<B: Bus>(machine: &Machine<'_, X86>, entry: &Cpu, bus: &mut B, sse: &mut Sse, x87: &mut X87State, wide: &mut [u8; 16], effect: Effect) -> Result<Result<u32, Fault>, Refused> {
    let mut four = [0u8; 4];
    let simd = |raised| Fault::Trap(Trap::SimdError(raised));
    Ok(match effect {
        Effect::Load { width, addr } => {
            let out = four.get_mut(..bytes(width)).ok_or(BROKEN)?;
            bus.load(machine.value(addr)?, out).map(|()| u32::from_le_bytes(four)).map_err(Fault::Memory)
        }
        Effect::Store { width, addr, value } => {
            four = machine.value(value)?.to_le_bytes();
            let data = four.get(..bytes(width)).ok_or(BROKEN)?;
            bus.store(machine.value(addr)?, data).map(|()| 0).map_err(Fault::Memory)
        }
        Effect::LoadWide { addr, span } => {
            let out = wide.get_mut(..usize::try_from(span.bytes()).map_err(|_| BROKEN)?).ok_or(BROKEN)?;
            bus.load(machine.value(addr)?, out).map(|()| 0).map_err(Fault::Memory)
        }
        // すぐ前の広い読み出しが `wide` に読んだ欄 (Block::well_formed が確かめた)。
        Effect::LoadLane { of: _, lane } => {
            let at = usize::from(lane).saturating_mul(4);
            let bytes = wide.get(at..at.saturating_add(4)).ok_or(BROKEN)?;
            Ok(u32::from_le_bytes(bytes.try_into().map_err(|_| BROKEN)?))
        }
        Effect::StoreWide { addr, chunk } => {
            let mut sixteen = [[0u8; 4]; 4];
            for (lane, bytes) in chunk.lanes().iter().zip(sixteen.iter_mut()) {
                *bytes = machine.value(*lane)?.to_le_bytes();
            }
            let sixteen = sixteen.as_flattened();
            let data = sixteen.get(..usize::try_from(chunk.span().bytes()).map_err(|_| BROKEN)?).ok_or(BROKEN)?;
            bus.store(machine.value(addr)?, data).map(|()| 0).map_err(Fault::Memory)
        }
        Effect::Trap { when, trap } => {
            if machine.value(when)? == 0 {
                Ok(0)
            } else {
                Err(Fault::Trap(trap))
            }
        }
        Effect::XmmLoad { xmm, lane } => Ok(u32::try_from((sse.reg(xmm) >> ((lane % 4) << 5)) & 0xFFFF_FFFF).map_err(|_| BROKEN)?),
        Effect::XmmStore { xmm, lane, value } => {
            let shift = (lane % 4) << 5;
            let cleared = sse.reg(xmm) & !(u128::from(u32::MAX) << shift);
            sse.set_xmm(xmm, cleared | (u128::from(machine.value(value)?) << shift));
            Ok(0)
        }
        Effect::Float(Float::Scalar { op, size, dst, low, high }) => sse.binary(Binary::Float(op.op(), FloatLanes::scalar(size)), dst, u128::from(quad(machine.value(low)?, machine.value(high)?))).map(|()| 0).map_err(simd),
        Effect::Mxcsr => Ok(sse.mxcsr()),
        Effect::Float(Float::FromInts { dst, values: [low, high] }) => {
            sse.from_ints(dst, [machine.value(low)?, machine.value(high)?]);
            Ok(0)
        }
        Effect::Float(Float::FromInt { size, dst, value }) => sse.from_int(size, dst, machine.value(value)?).map(|()| 0).map_err(simd),
        Effect::Float(Float::ToInt { size, fraction, low, high }) => sse.to_int(size, fraction, quad(machine.value(low)?, machine.value(high)?)).map_err(simd),
        // 二つの欄を一度に変換してフラグを立てる (参照実行器の CVTPS2PI と同じ。上の二つの欄は 0 で例外を起こさない)。
        Effect::Float(Float::ToIntPair { fraction, values: [low, high], upper }) => {
            let ints = sse.to_int_pair(fraction, quad(machine.value(low)?, machine.value(high)?));
            if ints.is_err() {
                // #XM で止まっても、実機は MMX の状態に移った後 (参照実行器と同じ)。
                let _ = x87.now.enter_mmx();
            }
            ints.map(|ints| sake_cpu::alu::low32(if upper { ints >> 32 } else { ints })).map_err(simd)
        }
        Effect::Float(Float::CompareFlags { size, signaling, a, low, high }) => sse.compare_flags(size, signaling, a, u128::from(quad(machine.value(low)?, machine.value(high)?))).map(Update::value).map_err(simd),
        Effect::Float(Float::Resize { from, dst, low, high }) => sse.binary(Binary::Resize(from), dst, u128::from(quad(machine.value(low)?, machine.value(high)?))).map(|()| 0).map_err(simd),
        Effect::Float(Float::Shift { op, lane, dst, count: [low, high] }) => sse.binary(Binary::Shift(op, lane), dst, u128::from(quad(machine.value(low)?, machine.value(high)?))).map(|()| 0).map_err(simd),
        Effect::Float(Float::Packed { op, size, dst, src }) => sse.binary(Binary::Float(op.op(), FloatLanes::packed(size)), dst, machine.whole(src)?).map(|()| 0).map_err(simd),
        Effect::Float(Float::Vector { op, dst, src }) => sse.binary(op.binary(), dst, machine.whole(src)?).map(|()| 0).map_err(simd),
        Effect::X87Wait => {
            if x87.now.pending() {
                Err(Fault::Trap(Trap::FloatError(x87.now.pending_error())))
            } else {
                Ok(0)
            }
        }
        Effect::X87(step) => {
            let [low, high, top] = step.src;
            let src = [machine.value(low)?, machine.value(high)?, machine.value(top)?];
            match x87::compute(bus, step, entry, x87.now, machine.value(step.flags)?, src, machine.value(step.offset)?).map_err(|()| BROKEN)? {
                Ok(computed) => {
                    let data = computed.written.get(..computed.len).ok_or(BROKEN)?;
                    let addr = machine.value(step.addr)?;
                    if !data.is_empty()
                        && let Err(fault) = bus.store(addr, data)
                    {
                        // 書けなかった MMX の命令は TOP だけを 0 にする (参照実行器の StoreFault::Top)。
                        if matches!(step.op, Unit::Mmx(_)) {
                            x87.now.clear_top();
                        }
                        return Ok(Err(Fault::Memory(fault)));
                    }
                    x87.stored = (!data.is_empty()).then_some((addr, data.len()));
                    x87.pending = Some(computed.fpu);
                    Ok(computed.value)
                }
                Err(trap) => Err(Fault::Trap(trap)),
            }
        }
    })
}

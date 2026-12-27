//! 性質の試験に使うブロックの形と、その作り方。

use proptest::prelude::*;
use sake_ssa::ir::{Block, Effect, Unit};
use sake_harness::{Observed, Seen};
use crate::harness::{Case, case, mmx_case, sse_case, stack_case, x87_case};

/// 命令の列の種類。
#[derive(Clone, Copy, Debug)]
pub(super) enum Shape {
    Integer,
    Sse,
    X87,
    Mmx,
    Stack,
}

/// ブロックの作用が読む・書くメモリのバイト数。XMM と MMX の値を書く作用も数える (x87 の命令が書くなら `None`)。
pub(super) fn touched(block: &Block) -> Option<[u32; 2]> {
    let [mut read, mut written] = [0u32; 2];
    for effect in &block.effects {
        match *effect {
            Effect::Load { .. } => read = read.saturating_add(effect.access().map_or(0, |(_, width)| width.bytes())),
            Effect::LoadWide { addr: _, span } => read = read.saturating_add(span.bytes()),
            Effect::Store { .. } => written = written.saturating_add(effect.access().map_or(0, |(_, width)| width.bytes())),
            Effect::StoreWide { addr: _, chunk } => written = written.saturating_add(chunk.span().bytes()),
            Effect::X87(step) => match step.op {
                Unit::Mmx(op) => written = written.saturating_add(op.stored_bits().unwrap_or(0) >> 3),
                Unit::X87(_) if step.writes() => return None,
                Unit::X87(_) => {}
            },
            Effect::Trap { .. } | Effect::LoadLane { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait => {
                if effect.access().is_some() {
                    return None;
                }
            }
        }
    }
    Some([read, written])
}

/// `case` の命令を `steps` 個、参照実行器で実行し、成功した読み書きのバイト数を数える (途中で止まれば `None`)。
pub(super) fn moved(case: &Case, steps: usize) -> Option<[u32; 2]> {
    let mut cpu = case.cpu;
    let mut ram = case.ram.clone();
    let mut bytes = [0u32; 2];
    let mut bus = Observed {
        bus: &mut ram,
        seen: |seen, _, len, _| {
            let at = match seen {
                Seen::Load => 0usize,
                Seen::Store => 1,
            };
            bytes[at] = bytes[at].saturating_add(u32::try_from(len).unwrap());
        },
    };
    for _ in 0..steps {
        sake_cpu::exec::step(&mut cpu, &mut bus).ok()?;
    }
    Some(bytes)
}

/// 種類と種と命令の数から作る、32 ビットの命令の列の場合。
pub(super) fn made((shape, seed, count): (Shape, u64, usize)) -> Case {
    match shape {
        Shape::Integer => case(seed, count),
        Shape::Sse => sse_case(seed, count),
        Shape::X87 => x87_case(seed, count),
        Shape::Mmx => mmx_case(seed, count),
        Shape::Stack => stack_case(seed),
    }
}

pub(super) fn plans() -> impl Strategy<Value = (Shape, u64, usize)> {
    (prop::sample::select(&[Shape::Integer, Shape::Sse, Shape::X87, Shape::Mmx, Shape::Stack][..]), any::<u64>(), 1..24usize)
}

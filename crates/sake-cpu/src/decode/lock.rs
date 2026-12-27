//! LOCK の接頭辞を付けられる命令と、命令の不可分さ。

use crate::inst::{Alu, Atomicity, BitOp, Op, Place, SelectorMove, StackOp};
use super::{DecodeError, Prefixes};

/// 命令 `op` が不可分か。
pub(super) fn atomicity(prefixes: &Prefixes, op: &Op) -> Result<Atomicity, DecodeError> {
    if prefixes.lock && !lockable(op) {
        return Err(DecodeError::Invalid);
    }
    // メモリと交換する XCHG は、LOCK が無くても不可分 (Intel SDM の XCHG)。
    let implicit = matches!(op, Op::Xchg { a: Place::Mem(_), .. });
    Ok(if prefixes.lock || implicit { Atomicity::Locked } else { Atomicity::Plain })
}

/// LOCK を付けてよい命令か (メモリを読んで書き換えるものだけ)。
pub(super) fn lockable(op: &Op) -> bool {
    let memory = |place: &Place| matches!(place, Place::Mem(_));
    match op {
        Op::Alu { op, dst, .. } => memory(dst) && *op != Alu::Cmp,
        Op::Unary { dst, .. } | Op::Xadd { dst, .. } | Op::Cmpxchg { dst, .. } => memory(dst),
        Op::Cmpxchg8b { .. } => true,
        Op::Xchg { a, .. } => memory(a),
        Op::Bit { op, base, .. } => memory(base) && *op != BitOp::Test,
        Op::Test { .. }
        | Op::Mov { .. }
        | Op::MovExtend { .. }
        | Op::Lea { .. }
        | Op::MulDiv { .. }
        | Op::Imul { .. }
        | Op::Shift { .. }
        | Op::DoubleShift { .. }
        | Op::BitScan { .. }
        | Op::Bswap { .. }
        | Op::Setcc { .. }
        | Op::Cmov { .. }
        | Op::Stack(
            StackOp::Push { .. }
            | StackOp::Pop { .. }
            | StackOp::Pushad { .. }
            | StackOp::Popad { .. }
            | StackOp::Pushf { .. }
            | StackOp::Popf { .. },
        )
        | Op::Lahf
        | Op::Sahf
        | Op::Flag(_)
        | Op::Extend { .. }
        | Op::SignSplit { .. }
        | Op::Xlat { .. }
        | Op::Call { .. }
        | Op::Jmp { .. }
        | Op::Jcc { .. }
        | Op::Loop { .. }
        | Op::Ret { .. }
        | Op::Leave
        | Op::Str { .. }
        | Op::Nop
        | Op::Trap(_)
        | Op::Into
        | Op::X87(_)
        | Op::Sse(_)
        | Op::Mmx(_)
        | Op::Cpuid
        | Op::Rdtsc
        | Op::Selector(SelectorMove::Store { .. } | SelectorMove::Load { .. }) => false,
    }
}

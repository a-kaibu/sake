//! CPU の例外の意味と記録。

use sake_cpu::inst::Trap;
use sake_cpu::Cpu;
use crate::end::Signal;
use super::FROM_KERNEL;

/// 最後の例外の記録 (カーネルがスレッドに覚える番号・誤りの符号・番地と、siginfo の原因)。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Exception {
    pub(super) trap: u32,
    pub(super) error: u32,
    /// CR2。
    pub(super) address: u32,
    /// si_code。
    pub(super) code: u32,
    /// si_addr。
    pub(super) at: u32,
    /// 枠のフラグに RF を立てる (失敗した命令をやり直せる種類の例外)。
    pub(super) faulting: bool,
}

/// CPU の例外の意味。
///
/// # 契約
/// - 後: システムコールの割り込みでなければ、Linux が利用者のプロセスに送るシグナル。他の割り込みは、許されない命令と同じ @test(faults_end_with_the_same_signal_as_linux)
pub(super) const fn signal(trap: Trap) -> Signal {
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
pub(super) fn recorded(cpu: &Cpu, trap: Trap, before: Exception) -> Exception {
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
pub(super) const fn float_code(pending: u32) -> u32 {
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

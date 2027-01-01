//! CPU の例外の意味と記録。

use sake_linux_core::signals::frame64::float_code;
use sake_x64::inst::Trap;
use sake_x64::Cpu;

use crate::end::{End, Signal, Unsupported};

/// カーネルが送ったことを示す si_code (SI_KERNEL)。
pub(super) const FROM_KERNEL: u32 = 0x80;

/// 最後の例外の記録 (カーネルがスレッドに覚える番号・誤りの符号・番地と、siginfo の原因)。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Exception {
    pub(super) trap: u64,
    pub(super) error: u64,
    /// CR2。
    pub(super) address: u64,
    /// si_code。
    pub(super) code: u32,
    /// si_addr。
    pub(super) at: u64,
    /// 枠のフラグに RF を立てる (失敗した命令をやり直せる種類の例外)。
    pub(super) faulting: bool,
}

/// CPU の例外の意味。
///
/// # 契約
/// - 拒む: 64 ビットのプロセスの `int 0x80` (32 ビットの呼び出し) なら `Unsupported::Instruction`
/// - 後: Linux が利用者のプロセスに送るシグナル @test(sake-linux::native x86_64_programs_match_linux)
pub(super) fn signal(trap: Trap, pc: u64) -> Result<Signal, End> {
    Ok(match trap {
        Trap::DivideError(_) | Trap::FloatError(_) | Trap::SimdError(_) => Signal::FLOATING_POINT,
        Trap::InvalidOpcode => Signal::ILLEGAL_INSTRUCTION,
        Trap::Stack => Signal::BUS,
        Trap::Breakpoint | Trap::SingleStep | Trap::Int1 | Trap::Interrupt(3) => Signal::TRAP,
        Trap::Interrupt(0x80) => return Err(End::Unsupported(Unsupported::Instruction { pc, bytes: vec![0xCD, 0x80] })),
        Trap::Privileged | Trap::TooLong | Trap::Interrupt(_) | Trap::Protection => Signal::SEGMENTATION,
    })
}

/// CPU の例外 `trap` の記録。`cpu` は例外の後の状態。
///
/// # 契約
/// - 後: Linux が SIGFPE・SIGILL・SIGTRAP・SIGBUS・SIGSEGV に付けるのと同じ番号と原因 @test(sake-linux::native x86_64_handlers_run_like_linux)
pub(super) fn recorded(cpu: &Cpu, trap: Trap, before: Exception) -> Exception {
    let here = cpu.rip;
    // (番号, 誤りの符号, si_code, si_addr, 失敗した命令をやり直す種類か)
    let (number, error, code, at, faulting) = match trap {
        Trap::DivideError(_) => (0, 0, 1, here, true),
        Trap::InvalidOpcode => (6, 0, 2, here, true),
        Trap::Privileged | Trap::TooLong | Trap::Protection => (13, 0, FROM_KERNEL, 0, true),
        Trap::Stack => (12, 0, FROM_KERNEL, 0, true),
        Trap::Breakpoint | Trap::Interrupt(3) => (3, 0, FROM_KERNEL, 0, false),
        Trap::Interrupt(4) => (4, 0, FROM_KERNEL, 0, false),
        Trap::Interrupt(vector) => (13, u64::from(vector) << 3 | 2, FROM_KERNEL, 0, true),
        Trap::SingleStep => (1, 0, 2, here, false),
        Trap::Int1 => (1, 0, 1, here, false),
        Trap::FloatError(_) => (16, 0, float_code(u32::from(cpu.fpu.status()) & !u32::from(cpu.fpu.control())), here, true),
        Trap::SimdError(_) => (19, 0, float_code(u32::from(cpu.mxcsr.bits()) & !(u32::from(cpu.mxcsr.bits()) >> 7)), here, true),
    };
    Exception { trap: number, error, address: before.address, code, at, faulting }
}

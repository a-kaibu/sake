//! CPU の例外。

use sake_x64::inst::Trap;

use crate::end::{End, Signal, Unsupported};

/// CPU の例外の終わり方。
///
/// # 契約
/// - 後: XNU の `user_trap` と `ux_exception` が決めるシグナル (スタックの正準でない番地は SIGILL)。利用者の割り込みの口は対応範囲の外 @test(traps_end_with_the_signal_xnu_chooses)
pub(super) const fn trapped(trap: Trap) -> End {
    End::Signaled(match trap {
        Trap::DivideError(_) | Trap::FloatError(_) | Trap::SimdError(_) | Trap::Interrupt(4) => Signal::FloatingPoint,
        Trap::InvalidOpcode | Trap::Stack => Signal::IllegalInstruction,
        Trap::Breakpoint | Trap::SingleStep | Trap::Int1 | Trap::Interrupt(3) => Signal::Trap,
        Trap::Interrupt(vector @ 0x80..=0x83) => return End::Unsupported(Unsupported::Interrupt(vector)),
        Trap::Privileged | Trap::TooLong | Trap::Protection | Trap::Interrupt(_) => Signal::Segmentation,
    })
}

//! シグナルのシステムコール。

use crate::calls::time::Shape;

/// シグナルの呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalCall {
    /// rt_sigaction。
    Action,
    /// rt_sigprocmask。
    Mask,
    /// sigaltstack。
    Stack,
    /// rt_sigsuspend。
    Suspend,
    /// sigsuspend (i386)。
    OldSuspend,
    /// pause (i386)。
    Pause,
    /// rt_sigtimedwait と rt_sigtimedwait_time64。値は待つ時間の形。
    Wait(Shape),
    /// rt_sigpending。
    Pending,
}

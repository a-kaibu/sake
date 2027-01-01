//! 待機可能タイマ (kernel32 の `CreateWaitableTimer*`・`OpenWaitableTimer*`・`SetWaitableTimer`・`CancelWaitableTimer`)。作る・開く・閉じる規則は
//! [`crate::win::kernel32::named`] にある。
//!
//! タイマは kome の合図 (手動なら待ちで減らない、自動なら待ちが成立するたびに 1 減る、上限 1) と、それへ
//! 通知する kome のタイマの組である。SetWaitableTimer はタイマを期限以後の最初の時計の割り込みに合わせ、
//! 合図を 0 に戻す。古い体験版 (BGI) は、相対の期限で手動のタイマを設定し、警告可能な
//! WaitForSingleObjectEx で待って一コマの時間を刻む (guest/waittimer.golden)。

use sake::win::api::{Api, api};
use sake::win::kernel32::namespace::namespace;
use sake::win::kernel32::waitable::seat::timers;
use sake_kernel32_core::sync::creators::{create_waitable_timer_a, create_waitable_timer_w, create_waitable_timer_ex_a, create_waitable_timer_ex_w, open_waitable_timer_a, open_waitable_timer_w};
use sake_kernel32_core::wait::timer::calls::{cancel_waitable_timer, set_waitable_timer, set_waitable_timer_ex};

/// 待機可能タイマの関数。
pub static APIS: [Api; 9] = [
    api!(Kernel32, "CreateWaitableTimerA", pure(namespace) create_waitable_timer_a),
    api!(Kernel32, "CreateWaitableTimerW", pure(namespace) create_waitable_timer_w),
    api!(Kernel32, "CreateWaitableTimerExA", pure(namespace) create_waitable_timer_ex_a),
    api!(Kernel32, "CreateWaitableTimerExW", pure(namespace) create_waitable_timer_ex_w),
    api!(Kernel32, "OpenWaitableTimerA", pure(namespace) open_waitable_timer_a),
    api!(Kernel32, "OpenWaitableTimerW", pure(namespace) open_waitable_timer_w),
    api!(Kernel32, "SetWaitableTimer", narrow pure(timers) set_waitable_timer),
    api!(Kernel32, "SetWaitableTimerEx", narrow pure(timers) set_waitable_timer_ex),
    api!(Kernel32, "CancelWaitableTimer", narrow pure(timers) cancel_waitable_timer),
];

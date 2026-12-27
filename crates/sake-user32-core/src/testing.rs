//! 試験で使う値の作り方。

use kome::{InstanceId, ThreadId};

/// 番号 `number` のスレッド。
pub(crate) fn thread_of(number: u32) -> ThreadId {
    ThreadId::saved(number, core::num::NonZeroU32::MIN, InstanceId::new(1))
}

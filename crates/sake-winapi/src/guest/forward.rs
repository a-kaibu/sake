//! 持っている [`Memory`] へそのまま渡す書き方と、試験の模型の道具。

use core::num::NonZeroU32;

use kome::InstanceId;

use super::{Memory, ProcessId, Va};
use crate::step::Halt;

impl<M: Memory + ?Sized> Memory for &mut M {
    fn load(&mut self, process: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        (**self).load(process, at, into)
    }

    fn store(&mut self, process: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        (**self).store(process, at, bytes)
    }

    fn writable(&mut self, process: ProcessId, at: Va, len: usize) -> Result<(), Halt> {
        (**self).writable(process, at, len)
    }
}

/// 欄 `$field` の持つ [`Memory`] へ、そのまま渡す `$type` の [`Memory`] を書く。
#[macro_export]
macro_rules! forward_memory {
    ($type:ty, $field:ident) => {
        impl $crate::guest::Memory for $type {
            fn load(&mut self, process: $crate::guest::ProcessId, at: $crate::guest::Va, into: &mut [u8]) -> Result<(), $crate::step::Halt> {
                $crate::guest::Memory::load(&mut self.$field, process, at, into)
            }

            fn store(&mut self, process: $crate::guest::ProcessId, at: $crate::guest::Va, bytes: &[u8]) -> Result<(), $crate::step::Halt> {
                $crate::guest::Memory::store(&mut self.$field, process, at, bytes)
            }

            fn writable(&mut self, process: $crate::guest::ProcessId, at: $crate::guest::Va, len: usize) -> Result<(), $crate::step::Halt> {
                $crate::guest::Memory::writable(&mut self.$field, process, at, len)
            }
        }
    };
}

/// プロセスを一つだけ持つメモリの、そのプロセス。
#[must_use]
pub const fn sole_process() -> ProcessId {
    ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

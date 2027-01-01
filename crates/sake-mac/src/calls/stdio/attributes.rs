//! `pthread_attr_*` と `pthread_detach`。欄の形は [`sake_mac_core::attributes`] が持つ。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_geom::Span;
use sake_guestmem::region::Region;
use sake_mac_core::attributes;
use sake_mac_core::threads::{Id, Refused, STACK, Stack};
use sake_process::input::Input;

use super::super::{Service, Stop};
use crate::end::Case;

const INVALID: u64 = 22;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 属性 `at` のスタックの大きさ。作っていない欄への呼び出しは確かめていない。
    pub(super) fn stack_asked(&mut self, at: u64) -> Result<u64, Stop> {
        let bytes = self.take(at, attributes::BYTES)?;
        attributes::stack_of(&bytes).ok_or(Stop::Unmeasured(Case::Format))
    }

    /// `pthread_attr_init(attributes)`。
    pub(super) fn thread_attributes_made(&mut self, at: u64) -> Result<u64, Stop> {
        self.store(at, &attributes::written(STACK))?;
        Ok(0)
    }

    /// `pthread_attr_destroy(attributes)`。
    pub(super) fn thread_attributes_gone(&mut self, at: u64) -> Result<u64, Stop> {
        self.stack_asked(at)?;
        self.store(at, &[0; attributes::BYTES])?;
        Ok(0)
    }

    /// `pthread_attr_setstacksize(attributes, size)`。
    pub(super) fn stack_sized(&mut self, at: u64, size: u64) -> Result<u64, Stop> {
        self.stack_asked(at)?;
        if !attributes::accepted(size) {
            return Ok(INVALID);
        }
        self.store(at, &attributes::written(size))?;
        Ok(0)
    }

    /// 終わったスレッドのスタックを返す。
    pub(super) fn unmap_stack(&mut self, stack: Stack) -> Result<(), Stop> {
        self.memory.unmap(Span { start: stack.base, len: stack.size })?;
        Ok(())
    }

    /// `pthread_detach(thread)`。
    pub(super) fn detach_thread(&mut self, thread: u64) -> Result<u64, Stop> {
        match self.libc.threads.detach(Id(thread)) {
            Ok(None) => Ok(0),
            Ok(Some(stack)) => self.unmap_stack(stack).map(|()| 0),
            Err(Refused::Detached) => Ok(INVALID),
            // (無いスレッドと、待たれているスレッドを切り離す形は確かめていない)
            Err(Refused::NoThread | Refused::Itself | Refused::Taken) => Err(Stop::Unmeasured(Case::Address)),
        }
    }
}

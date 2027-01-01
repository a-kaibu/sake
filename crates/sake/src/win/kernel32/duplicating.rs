//! DuplicateHandle ([`sake_winfiles::duplicating`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::handles::Object;
use sake_kernel32_core::sync::named;
use sake_winapi::args::Handle;
use sake_winapi::step::Halt;
pub use sake_winfiles::duplicating::{Duplicating, duplicate_handle};

use crate::win::ctx::Ctx;
use crate::win::kernel32::objects::Shared;
use crate::win::kernel32::{Kernel32, needs};
use crate::win::step::stopped;

/// 呼び出しの文脈を、DuplicateHandle の触る所にする。
pub fn duplicating<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Duplicating {
    ctx
}

const fn broken(what: &'static str) -> Halt {
    Halt::Broken(sake_core::end::Broken::State(what))
}

impl Duplicating for Ctx<'_, '_, Kernel32> {
    fn current_thread(&self) -> Result<u32, Halt> {
        needs::current_thread_id(self).map_err(stopped)
    }

    fn another(&mut self, object: Object) -> Result<Option<Handle>, Halt> {
        match object {
            Object::Event(event) => named::another(self, Shared::Event(event.object), event.rights),
            Object::Semaphore(semaphore) => named::another(self, Shared::Semaphore(semaphore.object), semaphore.rights),
            Object::Timer(timer) => named::another(self, Shared::Timer(timer.object), timer.rights),
            Object::Mutex(mutex) => named::another(self, Shared::Mutex(mutex.key), mutex.rights),
            Object::Thread(thread) => {
                let handle = inserted(self, object)?;
                needs::count_thread_handle(self, thread.id).ok_or(broken("写すスレッドの記録が無い"))?;
                Ok(Some(handle))
            }
            Object::File(key) => {
                let handle = inserted(self, object)?;
                self.parts().1.files.duplicated(key);
                Ok(Some(handle))
            }
            Object::Directory(key) => {
                let handle = inserted(self, object)?;
                self.parts().1.files.duplicated_directory(key);
                Ok(Some(handle))
            }
            Object::Pipe(end) => {
                let handle = inserted(self, object)?;
                self.dll_mut().pipes.duplicated(end).ok_or(broken("写すハンドルの指すパイプが無い"))?;
                Ok(Some(handle))
            }
            Object::Shared(shared) => {
                let handle = inserted(self, object)?;
                self.dll_mut().objects.opened(Shared::Resource(shared.key)).map_err(broken)?;
                Ok(Some(handle))
            }
            Object::Null
            | Object::ConsoleOutput(_)
            | Object::Process(_)
            | Object::Key(..)
            | Object::Change(_)
            | Object::ChildProcess(_)
            | Object::ChildThread(_)
            | Object::Token(..)
            | Object::Section(..)
            | Object::Port(_)
            | Object::Desktop
            | Object::Station
            | Object::Socket(_)
            | Object::Snapshot(_) => inserted(self, object).map(Some),
        }
    }
}

/// `object` を指すハンドルを表に足す。
fn inserted(ctx: &mut Ctx<'_, '_, Kernel32>, object: Object) -> Result<Handle, Halt> {
    ctx.parts().1.handles.insert(object).ok_or(Halt::Exhausted(kome::Resource::HostMemory))
}

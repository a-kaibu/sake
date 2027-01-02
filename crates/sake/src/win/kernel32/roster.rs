//! 番号・優先度・割り当ての処理 ([`sake_kernel32_core::thread::calls`]) の触る所を、呼び出しの文脈にする。

use kome::ObjectId;
use sake_kernel32_core::handles::Object;
use sake_kernel32_core::thread::calls::Roster;
use sake_kernel32_core::thread::calls::grouped::Grouped;
use sake_kernel32_core::thread::calls::running::Running;
use sake_kernel32_core::thread::records::Records;
use sake_winapi::args::Handle;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::win::ThreadId;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs::{self, id_of};
use crate::win::step::stopped;

/// 呼び出しの文脈を、グループの割り当ての関数の触る所にする。
pub fn grouped<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Grouped {
    ctx
}

impl Grouped for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }
}

/// 呼び出しの文脈を、番号の関数の触る所にする。
pub fn roster<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Roster {
    ctx
}

impl Roster for Ctx<'_, '_, Kernel32> {
    fn pid(&self) -> u32 {
        self.core().pid
    }

    fn object(&self, handle: Handle) -> Option<Object> {
        self.core().handles.get(handle)
    }

    fn caller(&self) -> Result<u32, Halt> {
        id_of(self, self.thread()).map_err(stopped)
    }

    fn records(&mut self) -> &mut Records<ThreadId, ObjectId> {
        needs::records_mut(self)
    }

    fn own_thread(&self, id: u32) -> bool {
        needs::own_thread(self, id)
    }

    fn foreign_thread(&self, id: u32) -> bool {
        needs::foreign_thread(self, id)
    }

    fn insert(&mut self, object: Object) -> Option<Handle> {
        self.parts().1.handles.insert(object)
    }

    fn set_inherited(&mut self, handle: Handle, inherited: bool) {
        self.parts().1.handles.set_inherited(handle, inherited);
    }
}

/// 呼び出しの文脈を、止め・再開・譲りの関数の触る所にする。
pub fn running<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Running {
    ctx
}

impl Running for Ctx<'_, '_, Kernel32> {
    fn current(&self) -> ThreadId {
        self.thread()
    }

    fn suspend_count(&mut self, thread: ThreadId) -> Result<u32, Halt> {
        Ok(self.env().kernel.suspend_count(thread)?)
    }

    fn suspend(&mut self, thread: ThreadId) -> Result<u32, Halt> {
        Ok(self.env().kernel.suspend_thread(thread)?)
    }

    fn unsuspend(&mut self, thread: ThreadId) -> Result<u32, Halt> {
        Ok(self.env().kernel.unsuspend_thread(thread)?)
    }

    fn ready(&mut self) -> usize {
        self.env().kernel.ready_count()
    }
}

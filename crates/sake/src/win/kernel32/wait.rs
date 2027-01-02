//! 待つハンドルの中身 (kernel32 の待つ関数は [`sake_kernel32_core::wait::calls`])。

use kome::{Deadline, Kernel, ObjectId, ThreadId};
pub use sake_kernel32_core::wait::calls::{Clock, Started, deadline_after};
use sake_kernel32_core::handles::FileKey;
use sake_kernel32_core::wait::handles::{Outside};
use sake_kernel32_core::wait::signals::Signals;

use crate::win::ctx::{Ctx, DllState};
use crate::win::{Core, Env};

impl<D: DllState> Ctx<'_, '_, D> {
    /// 呼んだ今から数える時計 (待ちの処理へ貸す)。
    pub fn wait_clock(&mut self) -> Clock<'_> {
        let now = self.env().started();
        Clock { periods: &self.core().periods, now }
    }

    /// 呼んだ今から `millis` ミリ秒の待ちの期限 ([`deadline_after`])。
    #[must_use]
    pub fn wait_deadline(&mut self, millis: u32) -> Deadline {
        let now = self.env().started();
        deadline_after(&self.core().periods, now, millis)
    }
}

impl Outside for Core {
    fn exit_of(&self, id: u32) -> Option<ObjectId> {
        self.records.exit(id)
    }

    fn number_of(&self, thread: ThreadId) -> Option<u32> {
        self.threads.get(&thread).map(|state| state.id)
    }

    fn signal_of(&self, file: FileKey) -> Option<ObjectId> {
        self.asyncs.get(&file).map(|open| open.signal)
    }
}

impl Signals for Env<'_> {
    fn kernel(&mut self) -> &mut Kernel {
        self.kernel
    }
}

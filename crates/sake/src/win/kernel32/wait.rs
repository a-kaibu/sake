//! 待つハンドルの中身 (kernel32 の待つ関数は [`sake_kernel32_core::wait::calls`])。


use kome::{Deadline, Instant, Kernel, ObjectId, ProcessId, ThreadId};
pub use sake_kernel32_core::wait::calls::deadline_after;
use sake_kernel32_core::sync::EndKey;
use sake_kernel32_core::handles::FileKey;
use sake_kernel32_core::wait::handles::{Ends, Outside};
use sake_kernel32_core::wait::signals::Signals;

use crate::win::{Core, Env};

impl Core {
    /// 時刻 `now` から `millis` ミリ秒の待ちの期限 ([`deadline_after`])。
    #[must_use]
    pub fn deadline(&self, now: Instant, millis: u32) -> Deadline {
        deadline_after(&self.periods, now, millis)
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

impl Ends for super::pipe::Pipes {
    fn lamp_of(&self, end: EndKey, process: ProcessId) -> Option<ObjectId> {
        self.waited(end, process)
    }
}

impl Signals for Env<'_> {
    fn kernel(&mut self) -> &mut Kernel {
        self.kernel
    }
}

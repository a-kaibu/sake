//! 共有と排他の、待つこともできる範囲の錠 (kernel32 の LockFileEx・UnlockFileEx) の、呼び出しの文脈との口。
//!
//! 規則と待つスレッドの列は [`sake_winfiles::locking`] にある。

use kome::{ObjectId, ThreadId};
use sake_winfiles::locking::flush::Flushing;
pub use sake_winfiles::locking::{LockWaits, Waiting};
use sake_winfiles::locking::Locking;

use crate::end::End;
use crate::svc::files::{FileKey, Files};
use crate::win::{Core, Pending};
use crate::win::ctx::Ctx;
use crate::win::env::Env;
use crate::win::kernel32::{Kernel32, needs, park};
use crate::win::step::{Halt, stopped};
use sake_kernel32_core::wait::park::Benches as _;
use sake_kernel32_core::sync::EndKey;

impl Locking for Ctx<'_, '_, Kernel32> {
    fn files(&mut self) -> &mut Files {
        &mut self.parts().1.files
    }

    fn lock_waits(&mut self) -> &mut LockWaits {
        &mut self.dll_mut().lock_waits
    }

    fn pipe_busy(&self, end: EndKey) -> bool {
        self.dll().pipes.busy(end)
    }

    fn overlapped_file(&self, key: FileKey) -> bool {
        needs::async_files(self).contains_key(&key)
    }

    fn locker(&self) -> ThreadId {
        self.thread()
    }

    fn lock_signal(&mut self) -> Result<ObjectId, Halt> {
        self.own_signal()
    }

    fn wake(&mut self, thread: ThreadId) -> Result<(), Halt> {
        let (dll, core, env) = self.parts();
        park::wake(&dll.parking, env, (core.process, thread)).map_err(stopped)
    }

    fn request_done(&mut self, key: FileKey) {
        let (_, core, env) = self.parts();
        core.files.end(key, 0, None, env.host);
    }
}

/// 錠の関数の触る状態を借りる。
pub fn locking<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Locking {
    ctx
}

/// FlushFileBuffers の触る状態を借りる。
pub fn flushing<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Flushing {
    ctx
}

/// 待ち `pending` のまま終わったスレッド `thread` の後始末: 錠の列から外し、待つ間保持していた OVERLAPPED のイベントを放す。
///
/// # 契約
/// - 拒む: イベントを放せなければ `End`
/// - 後: 錠を待っていればそのファイルの要求を終え、プロセスが生きていれば (`alive`) 保持していたイベントを放す @test(sake::guests overlap::the_default_host_matches_windows)
/// - 失敗: 変えうる core, dll, env — 要求を終えた後で、イベントを放せずに止まる
#[flux_rs::spec(fn(&mut Kernel32, &mut Core, &mut Env, (ThreadId, Option<Pending>), bool) -> Result<(), End>)]
pub(in crate::win) fn thread_exited(dll: &mut Kernel32, core: &mut Core, env: &mut Env<'_>, (thread, pending): (ThreadId, Option<Pending>), alive: bool) -> Result<(), End> {
    let left = dll.lock_waits.forget(thread);
    if let Some(file) = left.key {
        core.files.end(file, 0, None, env.host);
    }
    if let Some(event) = left.event.or_else(|| pending.and_then(Pending::held_event)).filter(|_| alive) {
        env.kernel.release_object(core.process, event)?;
    }
    Ok(())
}

//! 待つハンドルの中身 (kernel32 の待つ関数は [`sake_kernel32_core::wait::calls`])。


use kome::{Deadline, Instant, ObjectId, ProcessId, ThreadId};
pub use sake_kernel32_core::wait::calls::deadline_after;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::sync::EndKey;
use sake_kernel32_core::wait::handles::{Ends, Handles, Held, Signalable, Unwaitable, Waitable};
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::Halt;

use crate::end::Broken;
use crate::win::Core;
use crate::win::handles::{Handle, MutexRef, Object, Signal};

/// SYNCHRONIZE (待つ権利)。
const SYNCHRONIZE: u32 = 0x0010_0000;

impl Core {
    /// 時刻 `now` から `millis` ミリ秒の待ちの期限 ([`deadline_after`])。
    #[must_use]
    pub fn deadline(&self, now: Instant, millis: u32) -> Deadline {
        deadline_after(&self.periods, now, millis)
    }
}

impl Handles for Core {
    /// # 契約
    /// - 拒む: スレッドのハンドルに記録が無ければ内部の不変条件の違反
    /// - 後: イベント・セマフォ・待機可能タイマ・ディレクトリの変化の通知・スレッド (終わりの合図)・子のプロセスとそのスレッドは合図、名前のパイプの端は端、mutex はその鍵、重ねて読み書きするファイルは開いたときの合図、他のファイルとコンソールとレジストリのキーとトークンは扱わない場合、写像と、待つ権利の無いスレッドとプロセスのハンドルと、無いハンドルは待てないもの @test(sake::guests waittimer::the_default_host_matches_windows) @test(sake::guests msgwait::the_default_host_matches_windows) @test(sake::guests waitmany::the_default_host_matches_windows)
    fn waited(&self, handle: Handle) -> Result<Held, Halt> {
        Ok(Held::Known(match self.handles.get(handle) {
            Some(Object::Event(Signal { rights, .. }) | Object::Semaphore(Signal { rights, .. }) | Object::Timer(Signal { rights, .. }) | Object::Mutex(MutexRef { rights, .. })) if rights.waits().is_err() => Waitable::Failed(Unwaitable::Forbidden),
            Some(Object::Event(signal) | Object::Semaphore(signal) | Object::Timer(signal)) => Waitable::Object(signal.object),
            Some(Object::Mutex(mutex)) => Waitable::Mutex(mutex.key),
            Some(Object::Thread(thread)) if thread.access & SYNCHRONIZE == 0 => Waitable::Failed(Unwaitable::Forbidden),
            Some(Object::Thread(thread)) => Waitable::Object(self.records.exit(thread.id).ok_or(Halt::Broken(Broken::State("スレッドのハンドルに記録が無い")))?),
            Some(Object::Process(access)) if access & SYNCHRONIZE == 0 => Waitable::Failed(Unwaitable::Forbidden),
            Some(Object::Process(_)) => Waitable::Ourselves,
            Some(Object::Change(watch)) => Waitable::Object(watch.signal),
            Some(Object::ChildProcess(child)) => Waitable::Object(child.exit),
            Some(Object::ChildThread(child)) => Waitable::Object(child.exit),
            Some(Object::Port(port)) => Waitable::Object(port.ready),
            Some(Object::Pipe(end)) => return Ok(Held::End(end)),
            Some(Object::File(key)) => self.asyncs.get(&key).map(|file| Waitable::Object(file.signal)).absent(Absent::Unset, Waitable::Refused(Kernel32Case::WaitFileOrConsole)),
            Some(Object::Directory(_) | Object::Null | Object::ConsoleOutput(_)) => Waitable::Refused(Kernel32Case::WaitFileOrConsole),
            Some(Object::Key(..) | Object::Desktop | Object::Station) => Waitable::Refused(Kernel32Case::RegistryKeyHandle),
            Some(Object::Token(..)) => Waitable::Refused(Kernel32Case::WaitToken),
            Some(Object::Socket(_)) => Waitable::Refused(Kernel32Case::WaitSocket),
            Some(Object::Section(..) | Object::Snapshot(_)) => Waitable::Failed(Unwaitable::Section),
            None => Waitable::Failed(Unwaitable::Missing),
        }))
    }

    fn signaled(&self, handle: Handle) -> Option<Signalable> {
        Some(match self.handles.get(handle)? {
            Object::Event(signal) => Signalable::Event(signal.rights.changes().map(|()| signal.object)),
            Object::Semaphore(signal) => Signalable::Semaphore(signal.rights.changes().map(|()| signal.object)),
            Object::Mutex(mutex) => Signalable::Mutex(mutex.key),
            Object::Null | Object::Pipe(_) | Object::ConsoleOutput(_) | Object::File(_) | Object::Thread(_) | Object::Process(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_)
            | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Change(_) | Object::Port(_) | Object::Key(..) | Object::Desktop | Object::Station => Signalable::Other,
        })
    }

    fn number_of(&self, thread: ThreadId) -> Option<u32> {
        self.threads.get(&thread).map(|state| state.id)
    }
}

impl Ends for super::pipe::Pipes {
    fn lamp_of(&self, end: EndKey, process: ProcessId) -> Option<ObjectId> {
        self.waited(end, process)
    }
}

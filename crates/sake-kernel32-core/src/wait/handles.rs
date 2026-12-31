//! 待つハンドルと、合図するハンドルの読み方。

#[cfg(kani)]
mod proofs;

use kome::{ObjectId, ProcessId, ThreadId};
use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::step::Halt;

use crate::cases::Kernel32Case;
use crate::handles::{FileKey, Handles, MutexRef, Object, Signal};
use crate::sync::{EndKey, MutexKey};

/// SYNCHRONIZE (待つ権利)。
const SYNCHRONIZE: u32 = 0x0010_0000;

/// GetCurrentProcess の返す疑似ハンドル。
const CURRENT_PROCESS: Handle = Handle(0xFFFF_FFFF);

/// GetCurrentThread の返す疑似ハンドル。
const CURRENT_THREAD: Handle = Handle(0xFFFF_FFFE);

/// 待てるハンドルの中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waitable {
    /// kome の合図で待つもの (イベント・セマフォ・待機可能タイマ・ディレクトリの変化の通知・スレッド・子のプロセスとそのスレッド)。
    Object(ObjectId),
    /// mutex (持ち主を決める待ち)。
    Mutex(MutexKey),
    /// 自分のプロセス。動いている間は合図されない。
    Ourselves,
    /// 待ちを扱わないハンドル。
    Refused(Kernel32Case),
    /// 待てないハンドル (WAIT_FAILED)。
    Failed(Unwaitable),
}

/// 待てないハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unwaitable {
    /// 表に無いハンドル。
    Missing,
    /// 写像かプロセスの一覧の写しのハンドル。
    Section,
    /// SYNCHRONIZE の権利の無い、待ち合わせのオブジェクトかスレッドのハンドル。
    Forbidden,
}

/// 待てないハンドルの最後のエラー (どちらも WAIT_FAILED を返す)。
///
/// # 契約
/// - 後: 無いハンドルは ERROR_INVALID_HANDLE、写像と、待つ権利の無いハンドルは ERROR_ACCESS_DENIED (guest/filemap2.golden の wait.*、guest/procthr.golden の ids open_thread) @kani(unwaitable_handles_fail_apart) @test(sake::guests filemap2::the_default_host_matches_windows)
#[must_use]
pub const fn unwaitable(handle: Unwaitable) -> WinError {
    match handle {
        Unwaitable::Missing => WinError::INVALID_HANDLE,
        Unwaitable::Section | Unwaitable::Forbidden => WinError::ACCESS_DENIED,
    }
}

/// 合図できるハンドルの中身。`Err` は、状態を変える権利が無いときの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signalable {
    /// イベント。
    Event(Result<ObjectId, WinError>),
    /// セマフォ。
    Semaphore(Result<ObjectId, WinError>),
    /// mutex。
    Mutex(MutexKey),
    /// 合図できないもの。
    Other,
}

/// ハンドルの指すもののうち、表の外にある記録の口。中身の型が `sake` にある。
pub trait Outside {
    /// 番号 `id` のスレッドが終わると立つ合図。記録が無ければ `None`。
    fn exit_of(&self, id: u32) -> Option<ObjectId>;

    /// 動いているスレッド `thread` の番号。
    fn number_of(&self, thread: ThreadId) -> Option<u32>;

    /// ファイル `file` を重ねて読み書きするために開いたときの合図。重ねない開き方なら `None`。
    fn signal_of(&self, file: FileKey) -> Option<ObjectId>;
}

/// 名前のパイプの端の表。中身の型が `sake` にある間の口。
pub trait Ends {
    /// プロセス `process` が端 `end` を待つときの合図。待ちを扱わない端は `None`。
    fn lamp_of(&self, end: EndKey, process: ProcessId) -> Option<ObjectId>;
}

/// プロセスのハンドルの引き方。
#[derive(Clone, Copy)]
pub struct Lookup<'a> {
    /// ハンドルの表。
    pub handles: &'a Handles,
    /// 表の外の記録。
    pub outside: &'a dyn Outside,
    /// パイプの端。
    pub ends: &'a dyn Ends,
    /// 呼んだプロセス。
    pub process: ProcessId,
}

impl Lookup<'_> {
    /// 開いているハンドル `handle` を待つときの中身 (疑似ハンドルは開いていない)。
    ///
    /// # Errors
    ///
    /// ハンドルの指すスレッドの記録が無い。
    ///
    /// # 契約
    /// - 拒む: スレッドのハンドルに記録が無ければ内部の不変条件の違反
    /// - 後: イベント・セマフォ・待機可能タイマ・ディレクトリの変化の通知・スレッド (終わりの合図)・子のプロセスとそのスレッドは合図、名前のパイプの端は端の合図 (扱わない端は扱わない場合)、mutex はその鍵、重ねて読み書きするファイルは開いたときの合図、他のファイルとコンソールとレジストリのキーとトークンは扱わない場合、写像と、待つ権利の無いスレッドとプロセスのハンドルと、無いハンドルは待てないもの @test(sake::guests waittimer::the_default_host_matches_windows) @test(sake::guests msgwait::the_default_host_matches_windows) @test(sake::guests waitmany::the_default_host_matches_windows)
    pub fn opened(&self, handle: Handle) -> Result<Waitable, Halt> {
        Ok(match self.handles.get(handle) {
            Some(Object::Event(Signal { rights, .. }) | Object::Semaphore(Signal { rights, .. }) | Object::Timer(Signal { rights, .. }) | Object::Mutex(MutexRef { rights, .. })) if rights.waits().is_err() => Waitable::Failed(Unwaitable::Forbidden),
            Some(Object::Event(signal) | Object::Semaphore(signal) | Object::Timer(signal)) => Waitable::Object(signal.object),
            Some(Object::Mutex(mutex)) => Waitable::Mutex(mutex.key),
            Some(Object::Thread(thread)) if thread.access & SYNCHRONIZE == 0 => Waitable::Failed(Unwaitable::Forbidden),
            Some(Object::Thread(thread)) => Waitable::Object(self.outside.exit_of(thread.id).ok_or(Halt::Broken(Broken::State("スレッドのハンドルに記録が無い")))?),
            Some(Object::Process(access)) if access & SYNCHRONIZE == 0 => Waitable::Failed(Unwaitable::Forbidden),
            Some(Object::Process(_)) => Waitable::Ourselves,
            Some(Object::Change(watch)) => Waitable::Object(watch.signal),
            Some(Object::ChildProcess(child)) => Waitable::Object(child.exit),
            Some(Object::ChildThread(child)) => Waitable::Object(child.exit),
            Some(Object::Port(port)) => Waitable::Object(port.ready),
            Some(Object::Pipe(end)) => self.ends.lamp_of(end, self.process).map(Waitable::Object).absent(Absent::Unset, Waitable::Refused(Kernel32Case::WaitFileOrConsole)),
            Some(Object::File(key)) => self.outside.signal_of(key).map(Waitable::Object).absent(Absent::Unset, Waitable::Refused(Kernel32Case::WaitFileOrConsole)),
            Some(Object::Directory(_) | Object::Null | Object::ConsoleOutput(_)) => Waitable::Refused(Kernel32Case::WaitFileOrConsole),
            Some(Object::Key(..) | Object::Desktop | Object::Station) => Waitable::Refused(Kernel32Case::RegistryKeyHandle),
            Some(Object::Token(..)) => Waitable::Refused(Kernel32Case::WaitToken),
            Some(Object::Socket(_)) => Waitable::Refused(Kernel32Case::WaitSocket),
            Some(Object::Section(..) | Object::Snapshot(_)) => Waitable::Failed(Unwaitable::Section),
            // 共有の資源のハンドルは SYNCHRONIZE の権利を持たない (guest/d3d11nthandle.golden の names.wait)。
            Some(Object::Shared(_)) => Waitable::Failed(Unwaitable::Forbidden),
            None => Waitable::Failed(Unwaitable::Missing),
        })
    }

    /// 一つのハンドルを待つときの中身。自分のプロセスとスレッドの疑似ハンドルは、待っている間は合図されない。
    ///
    /// # Errors
    ///
    /// ハンドルの指すスレッドの記録が無い。
    pub fn one(&self, handle: Handle) -> Result<Waitable, Halt> {
        if handle == CURRENT_PROCESS || handle == CURRENT_THREAD { Ok(Waitable::Ourselves) } else { self.opened(handle) }
    }

    /// 合図するハンドル `handle` の中身。無いハンドルは `None`、疑似ハンドルは合図できない。
    #[must_use]
    pub fn signaled(&self, handle: Handle) -> Option<Signalable> {
        if handle == CURRENT_PROCESS || handle == CURRENT_THREAD {
            return Some(Signalable::Other);
        }
        Some(match self.handles.get(handle)? {
            Object::Event(signal) => Signalable::Event(signal.rights.changes().map(|()| signal.object)),
            Object::Semaphore(signal) => Signalable::Semaphore(signal.rights.changes().map(|()| signal.object)),
            Object::Mutex(mutex) => Signalable::Mutex(mutex.key),
            Object::Null | Object::Pipe(_) | Object::ConsoleOutput(_) | Object::File(_) | Object::Thread(_) | Object::Process(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_)
            | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Change(_) | Object::Port(_) | Object::Key(..) | Object::Desktop | Object::Station | Object::Shared(_) => Signalable::Other,
        })
    }
}

/// 内部の不変条件の違反 `what`。
pub(super) const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

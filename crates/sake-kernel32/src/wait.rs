//! 待機 (kernel32 の WaitForSingleObject・WaitForSingleObjectEx)。
//!
//! 警告可能な待ちは、積まれた APC を [`super::apc::listen`] が配ってから始める。積まれた APC が無ければ、警告可能でない待ちと
//! 同じ答えになる (Windows 実機: guest/waittimer.golden の ex_*)。

#[cfg(kani)]
mod proofs;

use sake_kernel32_core::memory::regions::Region;
use sake::win::cases::Kernel32Case;
use kome::{ObjectId, WaitOutcome, WaitMode, WaitStart};
use sake::win::error::{WAIT_OBJECT_0, WAIT_TIMEOUT, WAIT_FAILED, WinError};
use sake::win::handles::{Handle, MutexRef, Object, Signal};
use sake::win::{Pending, Reply, state};
use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::win::ctx::{Ctx, DllState};
use sake::win::kernel32::{Kernel32, needs};
use crate::apc::{interrupted, listen};
use sake::win::kernel32::mutex::MutexKey;
use sake::win::args::{Bool32, Millis};
use sake::win::api::{Api, CURRENT_PROCESS, CURRENT_THREAD, FALSE, api, pseudo, unsupported};
use sake::win::kernel32::apc::Delivered;
use sake::win::kernel32::wait::deadline_after;

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "WaitForSingleObject", portable wait_for_single_object),
    api!(Kernel32, "WaitForSingleObjectEx", portable wait_for_single_object_ex),
];

/// # 契約
/// - 拒む: [`wait_one`] の拒むもの
/// - 後: [`wait_one`] と同じ @test(sake::guests waittimer::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`wait_one`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Millis)) -> Result<Reply, End>)]
fn wait_for_single_object(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, millis): (Handle, Millis)) -> Result<Reply, End> {
    wait_one(ctx, "WaitForSingleObject", handle.0, millis.0, Bool32(FALSE))
}

/// # 契約
/// - 拒む: [`wait_one`] の拒むもの
/// - 後: [`wait_one`] と同じ @test(sake::guests waittimer::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`wait_one`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Millis, Bool32)) -> Result<Reply, End>)]
fn wait_for_single_object_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, millis, alertable): (Handle, Millis, Bool32)) -> Result<Reply, End> {
    wait_one(ctx, "WaitForSingleObjectEx", handle.0, millis.0, alertable)
}

/// 一つのハンドルを `millis` ミリ秒まで、`alertable` が 0 でなければ警告可能に待つ (`api` は拒むときの名前)。
///
/// # 契約
/// - 拒む: ファイルとコンソールとレジストリのキーのハンドルの待機なら `End`。スレッドのハンドルに記録が無ければ内部の不変条件の違反
/// - 後: イベント・セマフォ・待機可能タイマ・スレッド・子のプロセスとそのスレッド (guest/childproc.golden の wait.*) は待ち (済めば WAIT_OBJECT_0 か WAIT_TIMEOUT、まだなら待たせる)、ミューテックスはその待ちへ渡す。自分のプロセスとスレッド (疑似ハンドルも) は期限まで待って WAIT_TIMEOUT @test(sake::guests dupself::the_default_host_matches_windows) @test(sake::guests apcwait::the_default_host_matches_windows)。写像のハンドルは ERROR_ACCESS_DENIED で WAIT_FAILED。無いハンドルなら ERROR_INVALID_HANDLE で WAIT_FAILED @test(sake::guests waittimer::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, u32, Bool32) -> Result<Reply, End>)]
fn wait_one(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, millis: u32, alertable: Bool32) -> Result<Reply, End> {
    let target = match aim(ctx, api, handle)? {
        Ok(target) => target,
        Err(error) => return ctx.fail(error, WAIT_FAILED),
    };
    start(ctx, target, millis, alertable)
}

/// 一つの待ちの対象。
#[derive(Clone, Copy, Debug)]
pub enum Target {
    /// kome の合図。
    Object(ObjectId),
    /// mutex。
    Mutex(MutexKey),
    /// 待つスレッド自身か、そのプロセス。待っている間は合図されない。
    Ourselves,
}

/// ハンドル `handle` を一つだけ待つときの対象。待てないハンドルなら最後のエラー (`api` は扱わないハンドルを拒むときの名前)。
pub fn aim(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Result<Target, WinError>, End> {
    if handle == CURRENT_PROCESS || handle == CURRENT_THREAD {
        return Ok(Ok(Target::Ourselves));
    }
    match waitable(ctx, handle)? {
        Waitable::Object(object) => Ok(Ok(Target::Object(object))),
        Waitable::Mutex(key) => Ok(Ok(Target::Mutex(key))),
        Waitable::Ourselves => Ok(Ok(Target::Ourselves)),
        Waitable::Refused(case) => Err(unsupported(api, case)),
        Waitable::Failed(handle) => Ok(Err(unwaitable(handle))),
    }
}

/// `target` を `millis` ミリ秒まで待つ。警告可能で積まれた手続きがあれば、対象を取らずにそれを呼ぶ。
pub fn start(ctx: &mut Ctx<'_, '_, Kernel32>, target: Target, millis: u32, alertable: Bool32) -> Result<Reply, End> {
    let thread = ctx.thread();
    let deadline = deadline_after(&ctx.core().periods, ctx.now(), millis);
    let alert = match listen(ctx, alertable, Delivered::Waited) {
        Ok(alert) => alert,
        Err(reply) => return Ok(reply),
    };
    let object;
    let objects: &[ObjectId] = match target {
        Target::Object(signal) => {
            object = [signal];
            &object
        }
        Target::Mutex(key) => return crate::mutex::wait(ctx, key, deadline, alert),
        Target::Ourselves => &[],
    };
    match or_limit(ctx.env().kernel.wait(thread, objects, WaitMode::Any, deadline, alert.interruptible()))? {
        Ok(WaitStart::Done(outcome)) => Ok(Reply::Return(wait_value(outcome)?)),
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Wait)),
        Err(_) => ctx.fail(WinError::NO_SYSTEM_RESOURCES, WAIT_FAILED),
    }
}

/// 待てないハンドルの最後のエラー (どちらも WAIT_FAILED を返す)。
///
/// # 契約
/// - 後: 無いハンドルは ERROR_INVALID_HANDLE、写像と、待つ権利の無いハンドルは ERROR_ACCESS_DENIED (guest/filemap2.golden の wait.*、guest/procthr.golden の ids open_thread) @kani(unwaitable_handles_fail_apart) @test(sake::guests filemap2::the_default_host_matches_windows)
pub(crate) const fn unwaitable(handle: Unwaitable) -> WinError {
    match handle {
        Unwaitable::Missing => WinError::INVALID_HANDLE,
        Unwaitable::Section | Unwaitable::Forbidden => WinError::ACCESS_DENIED,
    }
}

/// スレッドの置き場の待ち (SetThreadpoolWait) が断るときの例外に入る、無いハンドルの状態 (STATUS_INVALID_HANDLE)。
const STATUS_INVALID_HANDLE: u32 = 0xC000_0008;

/// 写像と、待つ権利の無いスレッドのハンドルの状態 (STATUS_ACCESS_DENIED)。
const STATUS_ACCESS_DENIED: u32 = 0xC000_0022;

/// ミューテックスのハンドルの状態 (guest/tptimer.golden の wait.mutex)。
const STATUS_MUTANT_REFUSED: u32 = 0xC000_00F1;

/// 待てる中身 `target` を、スレッドの置き場の待ちに置けない状態 (0 なら置ける)。扱わない中身は `Err`。
///
/// # 契約
/// - 拒む: [`Waitable::Refused`] なら、その使い方の `Err`
/// - 後: 合図は 0、mutex は 0xC00000F1、無いハンドルは STATUS_INVALID_HANDLE、写像と、待つ権利の無いスレッドのハンドルは STATUS_ACCESS_DENIED @kani(pool_wait_refusals) @test(sake::guests tptimer::the_default_host_matches_windows)
const fn refusal(target: &Waitable) -> Result<u32, Kernel32Case> {
    match target {
        Waitable::Object(_) => Ok(0),
        Waitable::Mutex(_) => Ok(STATUS_MUTANT_REFUSED),
        Waitable::Ourselves => Err(Kernel32Case::WaitProcess),
        Waitable::Failed(Unwaitable::Missing) => Ok(STATUS_INVALID_HANDLE),
        Waitable::Failed(Unwaitable::Section | Unwaitable::Forbidden) => Ok(STATUS_ACCESS_DENIED),
        Waitable::Refused(case) => Err(*case),
    }
}

/// `WaitRefusal(handle)`: kernelbase.dll の SetThreadpoolWait だけが呼ぶ、`handle` を待ちに置けない状態。
///
/// # 契約
/// - 拒む: 疑似ハンドルと、[`waitable`] が扱わない使い方とするハンドルなら `Unsupported`
/// - 後: [`refusal`] の状態。最後のエラーは変えない @test(sake::guests tptimer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
pub(crate) fn wait_refusal(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    const API: &str = "SetThreadpoolWait";
    pseudo(API, handle.0)?;
    let target = waitable(ctx, handle.0)?;
    refusal(&target).map(Reply::Return).map_err(|case| unsupported(API, case))
}

/// SYNCHRONIZE (待つ権利)。
const SYNCHRONIZE: u32 = 0x0010_0000;

/// 待てるハンドルの中身。
#[derive(Clone, Copy, Debug)]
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

/// kernel32 の関数の待ち `pending` が解けた。
///
/// # 契約
/// - 拒む: 他の関数の待ちなら内部の不変条件の違反。それぞれの待ちの続きの拒むもの
/// - 後: 待っていた関数の答え @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests iocp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — それぞれの待ちの続きの失敗
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, Kernel32>, pending: Pending, outcome: WaitOutcome) -> Result<Reply, End> {
    let thread = ctx.thread();
    if matches!(outcome, WaitOutcome::Interrupted) {
        return interrupted(ctx, pending);
    }
    match pending {
        Pending::Wait => wait_value(outcome).map(Reply::Return),
        Pending::Sleep => Ok(Reply::Return(0)),
        Pending::Mutex { key } => crate::mutex::woken(ctx, thread, key, outcome).map(Reply::Return),
        Pending::Many => crate::waitmany::woken(ctx, thread, outcome).map(Reply::Return),
        Pending::Section { .. } => crate::sync::woken(outcome),
        Pending::Park { address, mark } => crate::park::woken(ctx, thread, (Va::new(address), mark), outcome),
        Pending::Port { port, want } => crate::ports::woken_by(ctx, thread, port, want, outcome),
        Pending::Overlapped { io } => crate::overlapped::woken(ctx, io),
        Pending::PipeName => crate::pipe::waits::woken(ctx, outcome),
        Pending::Pipe { outs, notice } => crate::pipe::woken(ctx, outs, notice, outcome),
        Pending::FileLock { notice } => crate::lockex::woken(ctx, notice, outcome),
        Pending::Loader { .. } | Pending::Heap { .. } | Pending::Service | Pending::Leaf(_) | Pending::Transfer { .. } | Pending::Whole { .. } => Err(state("続きを持つ kernel32 の待ちでない")),
    }
}

/// 待ちを扱わないハンドルの中身 `object` の、扱わない使い方。待てる中身は `None`。
///
/// # 契約
/// - 拒む: 待てる中身は `None`
/// - 後: ファイルとコンソールは WaitFileOrConsole、レジストリのキーは RegistryKeyHandle、トークンは WaitToken、他は `None` @kani(wait_refused_handles) @test(sake::guests waittimer::the_default_host_matches_windows)
pub(super) const fn refused(object: &Object) -> Option<Kernel32Case> {
    match object {
        Object::File(_) | Object::Directory(_) | Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) => Some(Kernel32Case::WaitFileOrConsole),
        Object::Key(..) | Object::Desktop | Object::Station => Some(Kernel32Case::RegistryKeyHandle),
        Object::Token(..) => Some(Kernel32Case::WaitToken),
        Object::Socket(_) => Some(Kernel32Case::WaitSocket),
        Object::Event(_) | Object::Thread(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::Change(_) | Object::Port(_) | Object::Process(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Section(..) | Object::Snapshot(_) => None,
    }
}

/// ハンドル `handle` を待つときの中身。
///
/// # 契約
/// - 拒む: スレッドのハンドルに記録が無ければ内部の不変条件の違反
/// - 後: イベント・セマフォ・待機可能タイマ・ディレクトリの変化の通知・スレッド (終わりの合図)・子のプロセスとそのスレッドは合図、名前のパイプの端は端の合図、mutex はその鍵、他のファイルとコンソールとレジストリのキーとトークンは扱わない場合、写像と、待つ権利の無いスレッドとプロセスのハンドルと、無いハンドルは待てないもの @test(sake::guests waittimer::the_default_host_matches_windows) @test(sake::guests msgwait::the_default_host_matches_windows) @test(sake::guests waitmany::the_default_host_matches_windows)
pub fn waitable<D: DllState>(ctx: &Ctx<'_, '_, D>, handle: u32) -> Result<Waitable, End> {
    let (core, pipes, process) = (ctx.core(), needs::pipes(ctx), ctx.process());
    Ok(match core.handles.get(Handle(handle)) {
        Some(Object::Event(Signal { rights, .. }) | Object::Semaphore(Signal { rights, .. }) | Object::Timer(Signal { rights, .. }) | Object::Mutex(MutexRef { rights, .. })) if rights.waits().is_err() => Waitable::Failed(Unwaitable::Forbidden),
        Some(Object::Event(signal) | Object::Semaphore(signal) | Object::Timer(signal)) => Waitable::Object(signal.object),
        Some(Object::Change(watch)) => Waitable::Object(watch.signal),
        Some(Object::Thread(thread)) if thread.access & SYNCHRONIZE == 0 => Waitable::Failed(Unwaitable::Forbidden),
        Some(Object::Thread(thread)) => Waitable::Object(needs::exit_of(ctx, thread.id).ok_or(state("スレッドのハンドルに記録が無い"))?),
        Some(Object::Process(access)) if access & SYNCHRONIZE == 0 => Waitable::Failed(Unwaitable::Forbidden),
        Some(Object::Process(_)) => Waitable::Ourselves,
        Some(Object::ChildProcess(child)) => Waitable::Object(child.exit),
        Some(Object::ChildThread(child)) => Waitable::Object(child.exit),
        Some(Object::Mutex(mutex)) => Waitable::Mutex(mutex.key),
        Some(Object::Port(port)) => Waitable::Object(port.ready),
        Some(object @ Object::File(key)) => match needs::file_signal(ctx, key) {
            Some(signal) => Waitable::Object(signal),
            None => Waitable::Refused(refused(&object).ok_or(state("待ちを扱わないハンドルの使い方が無い"))?),
        },
        Some(object @ Object::Pipe(end)) => match pipes.waited(end, process) {
            Some(signal) => Waitable::Object(signal),
            None => Waitable::Refused(refused(&object).ok_or(state("待ちを扱わないハンドルの使い方が無い"))?),
        },
        Some(object @ (Object::Directory(_) | Object::Null | Object::ConsoleOutput(_) | Object::Key(..) | Object::Desktop | Object::Station | Object::Token(..) | Object::Socket(_))) => {
            Waitable::Refused(refused(&object).ok_or(state("待ちを扱わないハンドルの使い方が無い"))?)
        }
        Some(Object::Section(..) | Object::Snapshot(_)) => Waitable::Failed(Unwaitable::Section),
        None => Waitable::Failed(Unwaitable::Missing),
    })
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

/// 待機の結果を、`WaitForSingleObject` の返す値にする。
pub fn wait_value(outcome: WaitOutcome) -> Result<u32, End> {
    match outcome {
        WaitOutcome::Signaled { index } => (Region { base: WAIT_OBJECT_0, len: index }).end().ok_or(state("待機の対象の位置")),
        WaitOutcome::AllSignaled => Ok(WAIT_OBJECT_0),
        WaitOutcome::TimedOut => Ok(WAIT_TIMEOUT),
        WaitOutcome::Interrupted => Err(state("中断を受け付けない待機が中断された")),
    }
}

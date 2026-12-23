//! 待機 (kernel32 の WaitForSingleObject・WaitForSingleObjectEx)。
//!
//! sake にはスレッドへ APC (非同期の手続きの呼び出し) を積む API が無い (QueueUserAPC・ReadFileEx・WriteFileEx を
//! 持たず、SetWaitableTimer は完了の手続きを拒む。sake-lint apc-free)。積まれた APC が無い警告可能な待ちは、
//! 警告可能でない待ちと同じ答えになる (Windows 実機: guest/waittimer.golden の ex_*)。

use crate::win::cases::Kernel32Case;
use kome::{Deadline, Instant, Interruptible, ObjectId, ThreadId, WaitMode, WaitOutcome, WaitStart};

use crate::win::winmm::timer::Periods;

use crate::win::error::{INFINITE, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT, WinError};
use crate::win::handles::{Handle, MutexRef, Object, Signal};
use crate::win::api::{Api, api, pseudo, unsupported};
use crate::win::{Core, Pending, Reply, state};
use crate::end::{End, or_limit};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::mutex::MutexKey;

/// SYNCHRONIZE (待つ権利)。
const SYNCHRONIZE: u32 = 0x0010_0000;

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "WaitForSingleObject", wait_for_single_object),
    api!(Kernel32, "WaitForSingleObjectEx", wait_for_single_object_ex),
];

/// 今から `millis` ミリ秒の待ちの期限 (INFINITE なら無し)。0 は今 (待たずに確かめるだけ)、他は時計の割り込みで
/// 解ける ([`Periods::wake_after`]、Windows 実機: guest/sleepgrid.golden)。
///
/// # 契約
/// - 後: INFINITE なら `Deadline::Never`、0 なら今、他は今から `millis` ミリ秒の後の最初の時計の割り込み @test(sake::guests sleepgrid::the_default_host_matches_windows)
///
/// 篩型で絞らない: ミリ秒はどの値でも (期限を計算するだけ)
#[flux_rs::spec(fn(&Periods, Instant, u32) -> Deadline)]
pub(in crate::win) fn deadline_after(periods: &Periods, now: Instant, millis: u32) -> Deadline {
    match millis {
        INFINITE => Deadline::Never,
        0 => Deadline::At(now),
        _ => Deadline::At(periods.wake_after(now, millis)),
    }
}

/// # 契約
/// - 拒む: [`wait_one`] の拒むもの
/// - 後: [`wait_one`] と同じ @test(sake::guests waittimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`wait_one`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn wait_for_single_object(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, millis): (u32, u32)) -> Result<Reply, End> {
    wait_one(ctx, "WaitForSingleObject", handle, millis, Interruptible::No)
}

/// 警告可能な待ち (`alertable` が 0 でない) が kome の待ちで割り込みを受けるか。sake にはスレッドへ APC を積む
/// API が無く (sake-lint apc-free)、待ちを解く APC は来ないので、どの値でも割り込みを受けない。
///
/// # 契約
/// - 後: いつも `Interruptible::No` @test(sake::guests waittimer::the_default_host_matches_windows) @kani(wait_alertable_without_apcs)
///
/// 篩型で絞らない: BOOL はどの値でも (APC が無いので答えは同じ)
#[flux_rs::sig(fn(u32) -> Interruptible)]
pub(super) const fn alerts(alertable: u32) -> Interruptible {
    match alertable {
        0 | 1..=u32::MAX => Interruptible::No,
    }
}

/// # 契約
/// - 拒む: [`wait_one`] の拒むもの
/// - 後: [`wait_one`] を [`alerts`] の割り込みの受け方で待つ。積まれた APC はいつも無い (sake に APC を積む API が無い) ので、`alertable` は答えを変えない @test(sake::guests waittimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`wait_one`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn wait_for_single_object_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, millis, alertable): (u32, u32, u32)) -> Result<Reply, End> {
    wait_one(ctx, "WaitForSingleObjectEx", handle, millis, alerts(alertable))
}

/// 一つのハンドルを `millis` ミリ秒まで、割り込みの受け方 `interruptible` で待つ (`api` は拒むときの名前)。
///
/// # 契約
/// - 拒む: 疑似ハンドル、ファイルとコンソールとレジストリのキーのハンドルの待機、自分のプロセスのハンドルを 0 ミリ秒の他で待つことなら `End`。スレッドのハンドルに記録が無ければ内部の不変条件の違反
/// - 後: イベント・セマフォ・待機可能タイマ・スレッド・子のプロセスとそのスレッド (guest/childproc.golden の wait.*) は待ち (済めば WAIT_OBJECT_0 か WAIT_TIMEOUT、まだなら待たせる)、ミューテックスはその待ちへ渡す。自分のプロセスは WAIT_TIMEOUT @test(sake::guests dupself::the_default_host_matches_windows)。写像のハンドルは ERROR_ACCESS_DENIED で WAIT_FAILED。無いハンドルなら ERROR_INVALID_HANDLE で WAIT_FAILED @test(sake::guests waittimer::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを始める途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, u32, Interruptible) -> Result<Reply, End>)]
fn wait_one(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, millis: u32, interruptible: Interruptible) -> Result<Reply, End> {
    let thread = ctx.thread();
    pseudo(api, handle)?;
    let deadline = deadline_after(&ctx.core().periods, ctx.now(), millis);
    if let Some(Object::Process(access)) = ctx.core().handles.get(Handle(handle))
        && access & SYNCHRONIZE != 0
        && millis == 0
    {
        // 自分のプロセスは動いている間は合図されない。
        return Ok(Reply::Return(WAIT_TIMEOUT));
    }
    let object = match waitable(ctx.core(), handle)? {
        Waitable::Object(object) => object,
        Waitable::Mutex(key) => return crate::win::kernel32::mutex::wait(ctx, key, deadline),
        Waitable::Refused(case) => return Err(unsupported(api, case)),
        Waitable::Failed(handle) => return ctx.fail(unwaitable(handle), WAIT_FAILED),
    };
    match or_limit(ctx.env().kernel.wait(thread, &[object], WaitMode::Any, deadline, interruptible))? {
        Ok(WaitStart::Done(outcome)) => Ok(Reply::Return(wait_value(outcome)?)),
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Wait)),
        Err(_) => ctx.fail(WinError::NO_SYSTEM_RESOURCES, WAIT_FAILED),
    }
}

/// 待てるハンドルの中身。
#[derive(Clone, Copy, Debug)]
pub(in crate::win) enum Waitable {
    /// kome の合図で待つもの (イベント・セマフォ・待機可能タイマ・ディレクトリの変化の通知・スレッド・子のプロセスとそのスレッド)。
    Object(ObjectId),
    /// mutex (持ち主を決める待ち)。
    Mutex(MutexKey),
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — それぞれの待ちの続きの失敗
pub(in crate::win) fn resumed(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId, pending: Pending, outcome: WaitOutcome) -> Result<Reply, End> {
    match pending {
        Pending::Mutex { key } => super::mutex::woken(ctx, thread, key, outcome).map(Reply::Return),
        Pending::Many => super::waitmany::woken(ctx, thread, outcome).map(Reply::Return),
        Pending::Section { .. } => super::sync::woken(outcome),
        Pending::Park { address, mark } => super::park::woken(ctx, thread, address, mark, outcome),
        Pending::Port { port, want } => super::ports::woken_by(ctx, thread, port, want, outcome),
        Pending::Overlapped { io } => super::overlapped::woken(ctx, io),
        Pending::Pipe { outs, notice } => super::pipe::woken(ctx, outs, notice, outcome),
        Pending::FileLock { notice } => super::lockex::woken(ctx, notice, outcome),
        Pending::Wait | Pending::Sleep | Pending::Loader { .. } | Pending::Wave | Pending::Played | Pending::Timer | Pending::Reply | Pending::StepReply | Pending::Text(_) | Pending::MsgWait | Pending::Completion { .. } | Pending::Message { .. } | Pending::Transfer { .. } | Pending::Whole { .. } => Err(state("続きを持つ kernel32 の待ちでない")),
    }
}

/// 待ちを扱わないハンドルの中身 `object` の、扱わない使い方。待てる中身は `None`。
///
/// # 契約
/// - 拒む: 待てる中身は `None`
/// - 後: ファイルとコンソールは WaitFileOrConsole、レジストリのキーは RegistryKeyHandle、自分のプロセスは WaitProcess、トークンは WaitToken、他は `None` @kani(wait_refused_handles) @test(sake::guests waittimer::the_default_host_matches_windows)
///
/// 篩型で絞らない: 中身はどの値でも (種類を見るだけ)
#[flux_rs::spec(fn(&Object) -> Option<Kernel32Case>)]
pub(super) const fn refused(object: &Object) -> Option<Kernel32Case> {
    match object {
        Object::File(_) | Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) => Some(Kernel32Case::WaitFileOrConsole),
        Object::Key(..) | Object::Desktop | Object::Station => Some(Kernel32Case::RegistryKeyHandle),
        Object::Process(_) => Some(Kernel32Case::WaitProcess),
        Object::Token(_) => Some(Kernel32Case::WaitToken),
        Object::Socket(_) => Some(Kernel32Case::WaitSocket),
        Object::Event(_) | Object::Thread(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::Change(_) | Object::Port(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Section(..) | Object::Snapshot(_) => None,
    }
}

/// ハンドル `handle` を待つときの中身。
///
/// # 契約
/// - 拒む: スレッドのハンドルに記録が無ければ内部の不変条件の違反
/// - 後: イベント・セマフォ・待機可能タイマ・ディレクトリの変化の通知・スレッド (終わりの合図)・子のプロセスとそのスレッドは合図、mutex はその鍵、ファイルとコンソールとレジストリのキーと自分のプロセスとトークンは扱わない場合、写像と、待つ権利の無いスレッドのハンドルと、無いハンドルは待てないもの @test(sake::guests waittimer::the_default_host_matches_windows) @test(sake::guests msgwait::the_default_host_matches_windows) @test(sake::guests waitmany::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Core, u32) -> Result<Waitable, End>)]
pub(in crate::win) fn waitable(core: &Core, handle: u32) -> Result<Waitable, End> {
    Ok(match core.handles.get(Handle(handle)) {
        Some(Object::Event(Signal { rights, .. }) | Object::Semaphore(Signal { rights, .. }) | Object::Timer(Signal { rights, .. }) | Object::Mutex(MutexRef { rights, .. })) if rights.waits().is_err() => Waitable::Failed(Unwaitable::Forbidden),
        Some(Object::Event(signal) | Object::Semaphore(signal) | Object::Timer(signal)) => Waitable::Object(signal.object),
        Some(Object::Change(watch)) => Waitable::Object(watch.signal),
        Some(Object::Thread(thread)) if thread.access & SYNCHRONIZE == 0 => Waitable::Failed(Unwaitable::Forbidden),
        Some(Object::Thread(thread)) => Waitable::Object(core.records.exit(thread.id).ok_or(state("スレッドのハンドルに記録が無い"))?),
        Some(Object::ChildProcess(child)) => Waitable::Object(child.exit),
        Some(Object::ChildThread(child)) => Waitable::Object(child.exit),
        Some(Object::Mutex(mutex)) => Waitable::Mutex(mutex.key),
        Some(Object::Port(port)) => Waitable::Object(port.ready),
        Some(object @ Object::File(key)) => match core.asyncs.get(&key) {
            Some(file) => Waitable::Object(file.signal),
            None => Waitable::Refused(refused(&object).ok_or(state("待ちを扱わないハンドルの使い方が無い"))?),
        },
        Some(object @ (Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::Key(..) | Object::Desktop | Object::Station | Object::Process(_) | Object::Token(_) | Object::Socket(_))) => {
            Waitable::Refused(refused(&object).ok_or(state("待ちを扱わないハンドルの使い方が無い"))?)
        }
        Some(Object::Section(..) | Object::Snapshot(_)) => Waitable::Failed(Unwaitable::Section),
        None => Waitable::Failed(Unwaitable::Missing),
    })
}

/// 待てないハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Unwaitable {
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
#[flux_rs::sig(fn(Unwaitable) -> WinError)]
pub(in crate::win) const fn unwaitable(handle: Unwaitable) -> WinError {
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
///
/// 篩型で絞らない: 識別はどの値でも (種類を見るだけ)
#[flux_rs::spec(fn(&Waitable) -> Result<u32, Kernel32Case>)]
const fn refusal(target: &Waitable) -> Result<u32, Kernel32Case> {
    match target {
        Waitable::Object(_) => Ok(0),
        Waitable::Mutex(_) => Ok(STATUS_MUTANT_REFUSED),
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
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win) fn wait_refusal(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    const API: &str = "SetThreadpoolWait";
    pseudo(API, handle)?;
    let target = waitable(ctx.core(), handle)?;
    refusal(&target).map(Reply::Return).map_err(|case| unsupported(API, case))
}

#[cfg(kani)]
mod proofs;

/// 待機の結果を、`WaitForSingleObject` の返す値にする。
///
/// # 契約
/// - 拒む: 中断を受け付けない待機が中断されたか、位置が 32 ビットを超えれば内部の不変条件の違反
/// - 後: WAIT_OBJECT_0 に位置を足した値、全て揃えば WAIT_OBJECT_0、時間切れなら WAIT_TIMEOUT
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
#[flux_rs::spec(fn(WaitOutcome) -> Result<u32, End>)]
pub(in crate::win) fn wait_value(outcome: WaitOutcome) -> Result<u32, End> {
    match outcome {
        WaitOutcome::Signaled { index } => WAIT_OBJECT_0.checked_add(index).ok_or(state("待機の対象の位置")),
        WaitOutcome::AllSignaled => Ok(WAIT_OBJECT_0),
        WaitOutcome::TimedOut => Ok(WAIT_TIMEOUT),
        WaitOutcome::Interrupted => Err(state("中断を受け付けない待機が中断された")),
    }
}

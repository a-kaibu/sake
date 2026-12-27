//! mutex (kernel32 の `CreateMutex*`・`OpenMutex*`・`ReleaseMutex` と、mutex の `WaitForSingleObject`)。作る・開く・閉じる規則は
//! [`crate::win::kernel32::named`] にある。
//!
//! 名前つきの mutex はイベントと共有する名前空間 ([`crate::win::kernel32::objects`]) から引き、同じ名前の `CreateMutexA` と `OpenMutexA` は同じ mutex の別のハンドルを返す。
//! 最後のハンドルを閉じると mutex と名前が消える。名前は大文字と小文字を区別し、開く権利はハンドルの
//! 使い方を変えない (SYNCHRONIZE だけのハンドルでも放せる、guest/namedmutex.golden)。
//!
//! 持ち主 (スレッド ID) と重ねて持った数をホストが持ち、kome の合図 (取ると消える、上限 1) は
//! 持ち主が無いときだけ 1 にする。持ち主が待ち直すと数を重ねて直ぐに戻り、他のスレッドは合図を待つ。
//! 合図を取ったスレッドが持ち主になる。持ったまま終わったスレッドの mutex は捨てられ (持ち主を外して
//! 合図を 1 にする)、次に持つスレッドへ一度だけ WAIT_ABANDONED を返す (guest/mutex.golden)。

#[cfg(kani)]
mod proofs;

use sake_kernel32_core::wait::mutex::{Taken, Gave, Mutex, Refused};
use sake::win::cases::Kernel32Case;
use kome::{ObjectId, ThreadId, WaitOutcome, Deadline, Resource, SignalMode, SignalOp, SignalSpec, WaitMode, WaitStart};
use sake::win::api::{unsupported, Api, FALSE, TRUE, api, pseudo};
use sake::win::error::{WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT, WAIT_FAILED, WinError};
use sake::win::kernel32::needs::id_of;
use sake::win::{state, Pending, Reply};
use sake::end::{End, or_limit};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::mutex::MutexKey;
use sake::win::portable::SecurityIn;
use sake::win::args::{AccessMask, Ansi, Bool32, Flags, TextIn, Wide};
use crate::named::Recipe;
use sake::win::kernel32::rights::Kind;
use sake::win::handles::{Handle, Object};
use crate::apc::Alert;

/// mutex の関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "CreateMutexA", create_mutex_a),
    api!(Kernel32, "CreateMutexW", portable create_mutex_w),
    api!(Kernel32, "CreateMutexExA", create_mutex_ex_a),
    api!(Kernel32, "CreateMutexExW", create_mutex_ex_w),
    api!(Kernel32, "OpenMutexA", open_mutex_a),
    api!(Kernel32, "OpenMutexW", open_mutex_w),
    api!(Kernel32, "ReleaseMutex", portable release_mutex),
];

/// mutex を作る (呼び出したスレッドの分の合図の保持を一つ持つ)。
///
/// # 契約
/// - 拒む: 鍵が尽きれば合図を放してから `Limit`、呼んだスレッドの状態が無ければ `state` の失敗
/// - 後: `held` なら呼び出したスレッドが一度持つ mutex、でなければ持ち主の無い mutex の鍵。kome の資源が尽きれば None @test(sake::guests mutex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 合図を放してから止まる
pub(super) fn make(ctx: &mut Ctx<'_, '_, Kernel32>, held: bool) -> Result<Option<MutexKey>, End> {
    let process = ctx.process();
    let owner = if held { Some(id_of(ctx, ctx.thread())?) } else { None };
    let spec = SignalSpec::new(SignalMode::Consume, 1).starting_at(u64::from(owner.is_none()));
    let Ok(signal) = or_limit(ctx.env().kernel.create_object(process, spec))? else { return Ok(None) };
    let Some(key) = ctx.dll_mut().mutexes.add(Mutex::new(signal, owner)) else {
        ctx.env().kernel.release_object(process, signal)?;
        return Err(End::Limit(Resource::HostMemory));
    };
    Ok(Some(key))
}

/// `CreateMutexA`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: `owned` なら呼び出したスレッドが持つ mutex の [`named::create_whole`] の答え (名前は既定の ANSI コードページ) @test(sake::guests namedmutex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, Bool32, TextIn<Ansi>)) -> Result<Reply, End>)]
fn create_mutex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, owned, name): (SecurityIn, Bool32, TextIn<Ansi>)) -> Result<Reply, End> {
    crate::named::create_whole(ctx, "CreateMutexA", (security, name.into()), Recipe::Mutex { held: owned.0 != 0 })
}

/// `CreateMutexW`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: `owned` なら呼び出したスレッドが持つ mutex の [`named::create_whole`] の答え (名前は UTF-16) @test(sake::guests mutexw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, Bool32, TextIn<Wide>)) -> Result<Reply, End>)]
fn create_mutex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, owned, name): (SecurityIn, Bool32, TextIn<Wide>)) -> Result<Reply, End> {
    crate::named::create_whole(ctx, "CreateMutexW", (security, name.into()), Recipe::Mutex { held: owned.0 != 0 })
}

/// CreateMutexEx の旗 `flags` の、初めの状態。
///
/// # 契約
/// - 拒む: CREATE_MUTEX_INITIAL_OWNER (1) の外のビットがあれば None
/// - 後: 1 なら作ったスレッドが持つ mutex @kani(mutex_flags) @test(sake::guests syncex::the_default_host_matches_windows)
const fn flagged(flags: u32) -> Option<Recipe> {
    if flags & !1 != 0 { None } else { Some(Recipe::Mutex { held: flags != 0 }) }
}

/// `CreateMutexExA`。
///
/// # 契約
/// - 拒む: [`named::create`] の拒むもの
/// - 後: 旗の誤りは ERROR_INVALID_PARAMETER で NULL、他は [`flagged`] の mutex の [`named::create`] の答え (名前は既定の ANSI コードページ) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`named::create`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, TextIn<Ansi>, Flags, AccessMask)) -> Result<Reply, End>)]
fn create_mutex_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, name, flags, access): (SecurityIn, TextIn<Ansi>, Flags, AccessMask)) -> Result<Reply, End> {
    let Some(recipe) = flagged(flags.0) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    crate::named::create(ctx, "CreateMutexExA", (security, name.into()), recipe, access)
}

/// `CreateMutexExW`。
///
/// # 契約
/// - 拒む: [`named::create`] の拒むもの
/// - 後: 旗の誤りは ERROR_INVALID_PARAMETER で NULL、他は [`flagged`] の mutex の [`named::create`] の答え (名前は UTF-16) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`named::create`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, TextIn<Wide>, Flags, AccessMask)) -> Result<Reply, End>)]
fn create_mutex_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, name, flags, access): (SecurityIn, TextIn<Wide>, Flags, AccessMask)) -> Result<Reply, End> {
    let Some(recipe) = flagged(flags.0) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    crate::named::create(ctx, "CreateMutexExW", (security, name.into()), recipe, access)
}

/// `OpenMutexA`。
///
/// # 契約
/// - 拒む: [`named::open`] の拒むもの
/// - 後: mutex の [`named::open`] の答え (名前は既定の ANSI コードページ) @test(sake::guests namedmutex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End>)]
fn open_mutex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End> {
    crate::named::open(ctx, "OpenMutexA", Kind::Mutex, (access, inherit, name.into()))
}

/// `OpenMutexW`。
///
/// # 契約
/// - 拒む: [`named::open`] の拒むもの
/// - 後: mutex の [`named::open`] の答え (名前は UTF-16) @test(sake::guests mutexw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End>)]
fn open_mutex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End> {
    crate::named::open(ctx, "OpenMutexW", Kind::Mutex, (access, inherit, name.into()))
}

/// `ReleaseMutex(mutex)`。ハンドルの権利は見ない (SYNCHRONIZE だけのハンドルでも放せる)。
///
/// # 契約
/// - 拒む: 現在のプロセスとスレッドの疑似ハンドルは止める
/// - 後: 持ち主なら数を一つ減らして TRUE。持ち主でなければ ERROR_NOT_OWNER、mutex でないハンドルは ERROR_INVALID_HANDLE で FALSE @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 合図を変えられなければ止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn release_mutex(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    pseudo("ReleaseMutex", handle.0)?;
    let Some(Object::Mutex(mutex)) = ctx.core().handles.get(handle) else {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    };
    match give(ctx, mutex.key)? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(error) => ctx.fail(error, FALSE),
    }
}

/// 呼び出したスレッドが `key` の mutex を一度放す (ReleaseMutex)。
///
/// # 契約
/// - 拒む: 持ち主でなければ ERROR_NOT_OWNER。mutex の状態が無ければ `state` の失敗
/// - 後: 持った数が一つ減り、0 になれば持ち主を外して合図を 1 にする @test(sake::guests mutex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 合図を変えられなければ止まる
pub fn give(ctx: &mut Ctx<'_, '_, Kernel32>, key: MutexKey) -> Result<Result<(), WinError>, End> {
    let process = ctx.process();
    let me = id_of(ctx, ctx.thread())?;
    let mutex = ctx.dll_mut().mutexes.table.get_mut(&key).ok_or(state("mutex のハンドルに状態が無い"))?;
    match mutex.release(me) {
        Ok(Gave::Held) => {}
        Ok(Gave::Freed) => {
            let signal = mutex.signal();
            ctx.env().kernel.signal(process, signal, SignalOp::Add(1))?;
        }
        Err(Refused::NotOwner) => return Ok(Err(WinError::NOT_OWNER)),
        Err(Refused::NoCount) => return Err(state("mutex を持った回数")),
    }
    Ok(Ok(()))
}

/// スレッド `me` が `key` の mutex を持っているか (持っていれば待たずに重ねて持てる)。
///
/// # 契約
/// - 拒む: mutex の状態が無ければ `state` の失敗
/// - 後: 持ち主が `me` なら真 @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests waitmany::the_default_host_matches_windows)
pub(super) fn holds(kernel32: &Kernel32, key: MutexKey, me: u32) -> Result<bool, End> {
    Ok(kernel32.mutexes.table.get(&key).ok_or(state("mutex のハンドルに状態が無い"))?.held_by(me))
}

/// スレッドが `key` の mutex を待ち始めた (解けたか終わったときに [`left_waiting`] で除く)。
///
/// # 契約
/// - 拒む: mutex の状態が無いか、待つスレッドの数が溢れれば `state` の失敗
/// - 後: 待つスレッドの数が一つ増える @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests waitmany::the_default_host_matches_windows)
pub(super) fn entered_waiting(kernel32: &mut Kernel32, key: MutexKey) -> Result<(), End> {
    let mutex = kernel32.mutexes.table.get_mut(&key).ok_or(state("mutex の状態が無い"))?;
    mutex.enter_wait().ok_or(state("mutex を待つスレッドの数"))?;
    Ok(())
}

/// mutex を待つ。
///
/// # 契約
/// - 前: `key` は開いているハンドルの mutex @caller
/// - 拒む: mutex の状態が無ければ `state` の失敗、2^32 回重ねて持つことは止める
/// - 後: 持ち主なら数を重ねて WAIT_OBJECT_0。合図を取れれば持ち主になって WAIT_OBJECT_0 か WAIT_ABANDONED。取れなければ期限まで待つ。最後のエラーは変えない @test(sake::guests mutex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 待機を登録できなければ ERROR_NO_SYSTEM_RESOURCES と WAIT_FAILED
pub(crate) fn wait(ctx: &mut Ctx<'_, '_, Kernel32>, key: MutexKey, deadline: Deadline, alert: Alert) -> Result<Reply, End> {
    let thread = ctx.thread();
    let me = id_of(ctx, ctx.thread())?;
    if holds(ctx.dll(), key, me)? {
        hold_again(ctx.dll_mut(), "WaitForSingleObject", key)?;
        return Ok(Reply::Return(WAIT_OBJECT_0));
    }
    let signal = signal_of(ctx.dll(), key)?;
    match or_limit(ctx.env().kernel.wait(thread, &[signal], WaitMode::Any, deadline, alert.interruptible()))? {
        Ok(WaitStart::Done(WaitOutcome::TimedOut)) => Ok(Reply::Return(WAIT_TIMEOUT)),
        Ok(WaitStart::Done(_)) => Ok(Reply::Return(taken(took(ctx.dll_mut(), key, me)?))),
        Ok(WaitStart::Blocked) => {
            entered_waiting(ctx.dll_mut(), key)?;
            Ok(Reply::Block(Pending::Mutex { key }))
        }
        Err(_) => ctx.fail(WinError::NO_SYSTEM_RESOURCES, WAIT_FAILED),
    }
}

/// 持ち主になったスレッドの待機の値。
#[must_use]
pub const fn taken(taken: Taken) -> u32 {
    match taken {
        Taken::Released => WAIT_OBJECT_0,
        Taken::Abandoned => WAIT_ABANDONED,
    }
}

/// `key` の mutex の合図 (持ち主が無いときだけ 1)。
///
/// # 契約
/// - 拒む: mutex の状態が無ければ `state` の失敗
/// - 後: 合図の資源 @test(sake::guests waitmany::the_default_host_matches_windows)
pub fn signal_of(kernel32: &Kernel32, key: MutexKey) -> Result<ObjectId, End> {
    Ok(kernel32.mutexes.table.get(&key).ok_or(state("mutex のハンドルに状態が無い"))?.signal())
}

/// 持ち主が `key` の mutex をもう一度持つ (`api` は拒むときの名前)。
///
/// # 契約
/// - 前: 呼び出したスレッドが持ち主 ([`holds`]) @caller
/// - 拒む: mutex の状態が無ければ `state` の失敗、2^32 回重ねて持つことは止める
/// - 後: 持った数が一つ増える @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests waitmany::the_default_host_matches_windows)
pub fn hold_again(kernel32: &mut Kernel32, api: &'static str, key: MutexKey) -> Result<(), End> {
    let mutex = kernel32.mutexes.table.get_mut(&key).ok_or(state("mutex のハンドルに状態が無い"))?;
    mutex.hold_again().ok_or(unsupported(api, Kernel32Case::MutexRecursionOverflow))?;
    Ok(())
}

/// 合図を取ったスレッド `me` が `key` の mutex の持ち主になる。
///
/// # 契約
/// - 前: `key` の合図を取った @caller
/// - 拒む: mutex の状態が無ければ `state` の失敗
/// - 後: 持ち主は `me` で、値は捨てられていたか @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests waitmany::the_default_host_matches_windows)
pub fn took(kernel32: &mut Kernel32, key: MutexKey, me: u32) -> Result<Taken, End> {
    Ok(kernel32.mutexes.table.get_mut(&key).ok_or(state("待った mutex の状態が無い"))?.take(me))
}

/// 待っていたスレッドの待機が解けた。
///
/// # 契約
/// - 前: `thread` は `key` の mutex を待っていた @caller
/// - 拒む: 中断は状態の誤り
/// - 後: 合図を取れば持ち主になって WAIT_OBJECT_0 か WAIT_ABANDONED、時間切れなら WAIT_TIMEOUT @test(sake::guests mutex::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ThreadId, MutexKey, WaitOutcome) -> Result<u32, End>)]
pub(crate) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId, key: MutexKey, outcome: WaitOutcome) -> Result<u32, End> {
    let me = id_of(ctx, thread)?;
    let mutex = ctx.dll_mut().mutexes.table.get_mut(&key).ok_or(state("待った mutex の状態が無い"))?;
    let took = match outcome {
        WaitOutcome::TimedOut => false,
        WaitOutcome::Signaled { .. } | WaitOutcome::AllSignaled => true,
        WaitOutcome::Interrupted => return Err(state("中断を受け付けない待機が中断された")),
    };
    mutex.leave_wait().ok_or(state("mutex を待つスレッドの数"))?;
    Ok(if took { taken(mutex.take(me)) } else { WAIT_TIMEOUT })
}

/// 最後のハンドルの閉じた mutex の状態を消す。
///
/// # 契約
/// - 前: `key` の最後のハンドルを閉じた @caller
/// - 拒む: 待っているスレッドのある mutex の最後のハンドルを閉じることは止める。状態が無ければ `state` の失敗
/// - 後: `key` の状態は無い @test(sake::guests mutex::the_default_host_matches_windows)
pub(super) fn forget(kernel32: &mut Kernel32, key: MutexKey) -> Result<(), End> {
    let mutex = kernel32.mutexes.table.get(&key).ok_or(state("閉じる mutex の状態が無い"))?;
    if mutex.waited() {
        return Err(unsupported("CloseHandle", Kernel32Case::CloseWaitedMutex));
    }
    kernel32.mutexes.table.remove(&key);
    Ok(())
}

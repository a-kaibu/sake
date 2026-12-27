//! mutex (kernel32 の `CreateMutex*`・`OpenMutex*`・`ReleaseMutex`)。待ちは [`sake_kernel32_core::wait::calls`]。作る・開く・閉じる規則は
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

use sake_kernel32_core::wait::mutex::{Gave, Mutex, Refused};
use sake::win::cases::Kernel32Case;
use kome::{ObjectId, Resource, SignalMode, SignalOp, SignalSpec};
use sake::win::api::{unsupported, Api, FALSE, TRUE, api, pseudo};
use sake::win::error::WinError;
use sake::win::kernel32::needs::{self, id_of};
use sake::win::{state, Reply};
use sake::end::{End, or_limit};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::mutex::MutexKey;
use sake::win::portable::SecurityIn;
use sake::win::args::{AccessMask, Ansi, Bool32, Flags, TextIn, Wide};
use crate::named::Recipe;
use sake::win::kernel32::rights::Kind;
use sake::win::handles::{Handle, Object};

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
    let mutex = ctx.dll_mut().mutexes.get_mut(key).ok_or(state("mutex のハンドルに状態が無い"))?;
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

/// `key` の mutex の合図 (持ち主が無いときだけ 1)。
///
/// # 契約
/// - 拒む: mutex の状態が無ければ `state` の失敗
/// - 後: 合図の資源 @test(sake::guests waitmany::the_default_host_matches_windows)
pub fn signal_of(kernel32: &Kernel32, key: MutexKey) -> Result<ObjectId, End> {
    Ok(kernel32.mutexes.get(key).ok_or(state("mutex のハンドルに状態が無い"))?.signal())
}

/// 最後のハンドルの閉じた mutex の状態を消す。
///
/// # 契約
/// - 前: `key` の最後のハンドルを閉じた @caller
/// - 拒む: 待っているスレッドのある mutex の最後のハンドルを閉じることは止める。状態が無ければ `state` の失敗
/// - 後: `key` の状態は無い @test(sake::guests mutex::the_default_host_matches_windows)
pub(super) fn forget(ctx: &mut Ctx<'_, '_, Kernel32>, key: MutexKey) -> Result<(), End> {
    let signal = signal_of(ctx.dll(), key)?;
    if needs::awaited(ctx, signal) {
        return Err(unsupported("CloseHandle", Kernel32Case::CloseWaitedMutex));
    }
    ctx.dll_mut().mutexes.remove(key);
    Ok(())
}

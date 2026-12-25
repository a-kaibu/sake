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

use sake_save::Save;
use crate::win::cases::Kernel32Case;
use std::collections::BTreeMap;

use kome::{Deadline, ObjectId, Resource, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitOutcome, WaitStart};

use crate::guest::Va;
use crate::win::args::{AccessMask, Ansi, Bool32, Flags, TextIn, Wide};
use crate::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::kernel32::named::{self, Recipe};
use crate::win::kernel32::rights::Kind;
use crate::win::error::{WAIT_ABANDONED, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT, WinError};
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::sync::caller;
use crate::win::{Env, Pending, Reply, state};
use crate::end::{End, or_limit};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::apc::Alert;

/// mutex の関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "CreateMutexA", create_mutex_a),
    api!(Kernel32, "CreateMutexW", create_mutex_w),
    api!(Kernel32, "CreateMutexExA", create_mutex_ex_a),
    api!(Kernel32, "CreateMutexExW", create_mutex_ex_w),
    api!(Kernel32, "OpenMutexA", open_mutex_a),
    api!(Kernel32, "OpenMutexW", open_mutex_w),
    api!(Kernel32, "ReleaseMutex", release_mutex),
];

/// mutex を引く鍵 (作った順の番号)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct MutexKey(u32);

/// 一つの mutex。
#[derive(Debug, Save)]
pub(in crate::win) struct Mutex {
    /// 持ち主が無いときだけ 1 の合図。
    #[save(1)]
    signal: ObjectId,
    /// 持ち主のスレッド ID。
    #[save(2)]
    owner: Option<u32>,
    /// 持ち主が持った回数。
    #[save(3)]
    recursion: u32,
    /// 持ち主が持ったまま終わり、まだ誰も持っていない。
    #[save(4)]
    abandoned: bool,
    /// 合図を待っているスレッドの数。
    #[save(5)]
    waiters: u32,
}

impl Mutex {
    /// スレッド `me` が持ち主になり、待機の値を返す (捨てられていれば一度だけ WAIT_ABANDONED)。
    ///
    /// # 契約
    /// - 前: 合図を取った @caller
    /// - 拒む: なし
    /// - 後: 持ち主は `me`、数は 1、捨てられた印は消え、印が立っていれば WAIT_ABANDONED、でなければ WAIT_OBJECT_0 @test(sake::guests mutex::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    const fn take(&mut self, me: u32) -> u32 {
        self.owner = Some(me);
        self.recursion = 1;
        if core::mem::replace(&mut self.abandoned, false) { WAIT_ABANDONED } else { WAIT_OBJECT_0 }
    }
}

/// プロセスの mutex。名前とハンドルの数は [`Objects`](crate::win::kernel32::objects::Objects) が持つ。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Mutexes {
    #[save(1)]
    pub(in crate::win) table: BTreeMap<MutexKey, Mutex>,
    #[save(2)]
    next: u32,
    /// プロセスと共に終わったスレッドが捨て、まだ合図を 1 にしていないもの。
    #[save(3)]
    orphans: Vec<MutexKey>,
}

impl Mutexes {
    /// 終わったプロセスのスレッドが捨てた mutex の合図を、`holder` の答える、ハンドルを持つ他のプロセスから 1 にする。
    ///
    /// # 契約
    /// - 前: 終わったプロセスのハンドルは数え終え、残る mutex は他のプロセスがハンドルを持つ @caller
    /// - 拒む: ハンドルを持つプロセスが無ければ `state` の失敗、kome の失敗なら `End`
    /// - 後: 捨てられて残っている mutex は、待ちが一つ WAIT_ABANDONED で解ける @test(sake::guests timershare::the_default_host_matches_windows)
    /// - 変える: self, kernel
    /// - 失敗: 変えうる self, kernel — 一部の合図を立てた後で止まる
    pub(in crate::win) fn owner_ended(&mut self, kernel: &mut kome::Kernel, holder: impl Fn(MutexKey) -> Option<kome::ProcessId>) -> Result<(), End> {
        for key in core::mem::take(&mut self.orphans) {
            let Some(mutex) = self.table.get(&key) else { continue };
            let process = holder(key).ok_or(state("mutex のハンドルを持つプロセスが無い"))?;
            kernel.signal(process, mutex.signal, SignalOp::Add(1))?;
        }
        Ok(())
    }
}

/// mutex を作る (呼び出したスレッドの分の合図の保持を一つ持つ)。
///
/// # 契約
/// - 拒む: 鍵が尽きれば合図を放してから `Limit`、呼んだスレッドの状態が無ければ `state` の失敗
/// - 後: `held` なら呼び出したスレッドが一度持つ mutex、でなければ持ち主の無い mutex の鍵。kome の資源が尽きれば None @test(sake::guests mutex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を放してから止まる
pub(super) fn make(ctx: &mut Ctx<'_, '_, Kernel32>, held: bool) -> Result<Option<MutexKey>, End> {
    let process = ctx.process();
    let owner = if held { Some(caller(ctx, ctx.thread())?) } else { None };
    let spec = SignalSpec::new(SignalMode::Consume, 1).starting_at(u64::from(owner.is_none()));
    let Ok(signal) = or_limit(ctx.env().kernel.create_object(process, spec))? else { return Ok(None) };
    let key = MutexKey(ctx.dll().mutexes.next);
    let Some(next) = ctx.dll().mutexes.next.checked_add(1) else {
        ctx.env().kernel.release_object(process, signal)?;
        return Err(End::Limit(Resource::HostMemory));
    };
    let mutexes = &mut ctx.dll_mut().mutexes;
    mutexes.next = next;
    mutexes.table.insert(key, Mutex { signal, owner, recursion: u32::from(held), abandoned: false, waiters: 0 });
    Ok(Some(key))
}

/// `CreateMutexA`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: `owned` なら呼び出したスレッドが持つ mutex の [`named::create_whole`] の答え (名前は既定の ANSI コードページ) @test(sake::guests namedmutex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Bool32, TextIn<Ansi>)) -> Result<Reply, End>)]
fn create_mutex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, owned, name): (Va, Bool32, TextIn<Ansi>)) -> Result<Reply, End> {
    named::create_whole(ctx, "CreateMutexA", (security, name.into()), Recipe::Mutex { held: owned.0 != 0 })
}

/// `CreateMutexW`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: `owned` なら呼び出したスレッドが持つ mutex の [`named::create_whole`] の答え (名前は UTF-16) @test(sake::guests mutexw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Bool32, TextIn<Wide>)) -> Result<Reply, End>)]
fn create_mutex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, owned, name): (Va, Bool32, TextIn<Wide>)) -> Result<Reply, End> {
    named::create_whole(ctx, "CreateMutexW", (security, name.into()), Recipe::Mutex { held: owned.0 != 0 })
}

/// CreateMutexEx の旗 `flags` の、初めの状態。
///
/// # 契約
/// - 拒む: CREATE_MUTEX_INITIAL_OWNER (1) の外のビットがあれば None
/// - 後: 1 なら作ったスレッドが持つ mutex @kani(mutex_flags) @test(sake::guests syncex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
const fn flagged(flags: u32) -> Option<Recipe> {
    if flags & !1 != 0 { None } else { Some(Recipe::Mutex { held: flags != 0 }) }
}

/// `CreateMutexExA`。
///
/// # 契約
/// - 拒む: [`named::create`] の拒むもの
/// - 後: 旗の誤りは ERROR_INVALID_PARAMETER で NULL、他は [`flagged`] の mutex の [`named::create`] の答え (名前は既定の ANSI コードページ) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, TextIn<Ansi>, Flags, AccessMask)) -> Result<Reply, End>)]
fn create_mutex_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, name, flags, access): (Va, TextIn<Ansi>, Flags, AccessMask)) -> Result<Reply, End> {
    let Some(recipe) = flagged(flags.0) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    named::create(ctx, "CreateMutexExA", (security, name.into()), recipe, access)
}

/// `CreateMutexExW`。
///
/// # 契約
/// - 拒む: [`named::create`] の拒むもの
/// - 後: 旗の誤りは ERROR_INVALID_PARAMETER で NULL、他は [`flagged`] の mutex の [`named::create`] の答え (名前は UTF-16) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, TextIn<Wide>, Flags, AccessMask)) -> Result<Reply, End>)]
fn create_mutex_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, name, flags, access): (Va, TextIn<Wide>, Flags, AccessMask)) -> Result<Reply, End> {
    let Some(recipe) = flagged(flags.0) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    named::create(ctx, "CreateMutexExW", (security, name.into()), recipe, access)
}

/// `OpenMutexA`。
///
/// # 契約
/// - 拒む: [`named::open`] の拒むもの
/// - 後: mutex の [`named::open`] の答え (名前は既定の ANSI コードページ) @test(sake::guests namedmutex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End>)]
fn open_mutex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End> {
    named::open(ctx, "OpenMutexA", Kind::Mutex, (access, inherit, name.into()))
}

/// `OpenMutexW`。
///
/// # 契約
/// - 拒む: [`named::open`] の拒むもの
/// - 後: mutex の [`named::open`] の答え (名前は UTF-16) @test(sake::guests mutexw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End>)]
fn open_mutex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End> {
    named::open(ctx, "OpenMutexW", Kind::Mutex, (access, inherit, name.into()))
}

/// `ReleaseMutex(mutex)`。ハンドルの権利は見ない (SYNCHRONIZE だけのハンドルでも放せる)。
///
/// # 契約
/// - 拒む: 現在のプロセスとスレッドの疑似ハンドルは止める
/// - 後: 持ち主なら数を一つ減らして TRUE。持ち主でなければ ERROR_NOT_OWNER、mutex でないハンドルは ERROR_INVALID_HANDLE で FALSE @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を変えられなければ止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を変えられなければ止まる
pub(super) fn give(ctx: &mut Ctx<'_, '_, Kernel32>, key: MutexKey) -> Result<Result<(), WinError>, End> {
    let process = ctx.process();
    let me = caller(ctx, ctx.thread())?;
    let mutex = ctx.dll_mut().mutexes.table.get_mut(&key).ok_or(state("mutex のハンドルに状態が無い"))?;
    let left = match released((mutex.owner, mutex.recursion), me) {
        Ok(left) => left.ok_or(state("mutex を持った回数"))?,
        Err(error) => return Ok(Err(error)),
    };
    (mutex.owner, mutex.recursion) = left;
    if mutex.owner.is_none() {
        let signal = mutex.signal;
        ctx.env().kernel.signal(process, signal, SignalOp::Add(1))?;
    }
    Ok(Ok(()))
}

/// 持ち主と持った数 `(owner, held)` の mutex をスレッド `me` が一度放した後の、持ち主と持った数。
///
/// # 契約
/// - 拒む: 持ち主が `me` でなければ ERROR_NOT_OWNER、持った数が 0 なら `None`
/// - 後: 持った数が一つ減り、0 になれば持ち主が無い @kani(mutex_released) @test(sake::guests mutex::the_default_host_matches_windows)
///
/// 篩型で絞らない: スレッド ID と数はどの値でも (比べて一つ引くだけ)
fn released((owner, held): (Option<u32>, u32), me: u32) -> Result<Option<(Option<u32>, u32)>, WinError> {
    if owner != Some(me) {
        return Err(WinError::NOT_OWNER);
    }
    Ok(held.checked_sub(1).map(|left| (if left == 0 { None } else { owner }, left)))
}

/// `key` の mutex の合図 (持ち主が無いときだけ 1)。
///
/// # 契約
/// - 拒む: mutex の状態が無ければ `state` の失敗
/// - 後: 合図の資源 @test(sake::guests waitmany::the_default_host_matches_windows)
pub(super) fn signal_of(kernel32: &Kernel32, key: MutexKey) -> Result<ObjectId, End> {
    Ok(kernel32.mutexes.table.get(&key).ok_or(state("mutex のハンドルに状態が無い"))?.signal)
}

/// スレッド `me` が `key` の mutex を持っているか (持っていれば待たずに重ねて持てる)。
///
/// # 契約
/// - 拒む: mutex の状態が無ければ `state` の失敗
/// - 後: 持ち主が `me` なら真 @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests waitmany::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
pub(super) fn holds(kernel32: &Kernel32, key: MutexKey, me: u32) -> Result<bool, End> {
    Ok(kernel32.mutexes.table.get(&key).ok_or(state("mutex のハンドルに状態が無い"))?.owner == Some(me))
}

/// 持ち主が `key` の mutex をもう一度持つ (`api` は拒むときの名前)。
///
/// # 契約
/// - 前: 呼び出したスレッドが持ち主 ([`holds`]) @caller
/// - 拒む: mutex の状態が無ければ `state` の失敗、2^32 回重ねて持つことは止める
/// - 後: 持った数が一つ増える @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: kernel32
/// - 失敗: 何も変えない
pub(super) fn hold_again(kernel32: &mut Kernel32, api: &'static str, key: MutexKey) -> Result<(), End> {
    let mutex = kernel32.mutexes.table.get_mut(&key).ok_or(state("mutex のハンドルに状態が無い"))?;
    mutex.recursion = mutex.recursion.checked_add(1).ok_or(unsupported(api, Kernel32Case::MutexRecursionOverflow))?;
    Ok(())
}

/// 合図を取ったスレッド `me` が `key` の mutex の持ち主になる。
///
/// # 契約
/// - 前: `key` の合図を取った @caller
/// - 拒む: mutex の状態が無ければ `state` の失敗
/// - 後: 持ち主は `me` で、捨てられていれば WAIT_ABANDONED、でなければ WAIT_OBJECT_0 @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: kernel32
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (持ち主にするだけ)
pub(super) fn took(kernel32: &mut Kernel32, key: MutexKey, me: u32) -> Result<u32, End> {
    Ok(kernel32.mutexes.table.get_mut(&key).ok_or(state("待った mutex の状態が無い"))?.take(me))
}

/// スレッドが `key` の mutex を待ち始めた (解けたか終わったときに [`left_waiting`] で除く)。
///
/// # 契約
/// - 拒む: mutex の状態が無いか、待つスレッドの数が溢れれば `state` の失敗
/// - 後: 待つスレッドの数が一つ増える @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: kernel32
/// - 失敗: 何も変えない
pub(super) fn entered_waiting(kernel32: &mut Kernel32, key: MutexKey) -> Result<(), End> {
    let mutex = kernel32.mutexes.table.get_mut(&key).ok_or(state("mutex の状態が無い"))?;
    mutex.waiters = mutex.waiters.checked_add(1).ok_or(state("mutex を待つスレッドの数"))?;
    Ok(())
}

/// mutex を待つ。
///
/// # 契約
/// - 前: `key` は開いているハンドルの mutex @caller
/// - 拒む: mutex の状態が無ければ `state` の失敗、2^32 回重ねて持つことは止める
/// - 後: 持ち主なら数を重ねて WAIT_OBJECT_0。合図を取れれば持ち主になって WAIT_OBJECT_0 か WAIT_ABANDONED。取れなければ期限まで待つ。最後のエラーは変えない @test(sake::guests mutex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待機を登録できなければ ERROR_NO_SYSTEM_RESOURCES と WAIT_FAILED
pub(in crate::win) fn wait(ctx: &mut Ctx<'_, '_, Kernel32>, key: MutexKey, deadline: Deadline, alert: Alert) -> Result<Reply, End> {
    let thread = ctx.thread();
    let me = caller(ctx, ctx.thread())?;
    if holds(ctx.dll(), key, me)? {
        hold_again(ctx.dll_mut(), "WaitForSingleObject", key)?;
        return Ok(Reply::Return(WAIT_OBJECT_0));
    }
    let signal = signal_of(ctx.dll(), key)?;
    match or_limit(ctx.env().kernel.wait(thread, &[signal], WaitMode::Any, deadline, alert.interruptible()))? {
        Ok(WaitStart::Done(WaitOutcome::TimedOut)) => Ok(Reply::Return(WAIT_TIMEOUT)),
        Ok(WaitStart::Done(_)) => Ok(Reply::Return(took(ctx.dll_mut(), key, me)?)),
        Ok(WaitStart::Blocked) => {
            entered_waiting(ctx.dll_mut(), key)?;
            Ok(Reply::Block(Pending::Mutex { key }))
        }
        Err(_) => ctx.fail(WinError::NO_SYSTEM_RESOURCES, WAIT_FAILED),
    }
}

/// 待っていたスレッドの待機が解けた。
///
/// # 契約
/// - 前: `thread` は `key` の mutex を待っていた @caller
/// - 拒む: 中断は状態の誤り
/// - 後: 合図を取れば持ち主になって WAIT_OBJECT_0 か WAIT_ABANDONED、時間切れなら WAIT_TIMEOUT @test(sake::guests mutex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (起こすだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ThreadId, MutexKey, WaitOutcome) -> Result<u32, End>)]
pub(in crate::win) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId, key: MutexKey, outcome: WaitOutcome) -> Result<u32, End> {
    let me = caller(ctx, thread)?;
    let mutex = ctx.dll_mut().mutexes.table.get_mut(&key).ok_or(state("待った mutex の状態が無い"))?;
    let waiters = mutex.waiters.checked_sub(1).ok_or(state("mutex を待つスレッドの数"))?;
    let took = match outcome {
        WaitOutcome::TimedOut => false,
        WaitOutcome::Signaled { .. } | WaitOutcome::AllSignaled => true,
        WaitOutcome::Interrupted => return Err(state("中断を受け付けない待機が中断された")),
    };
    mutex.waiters = waiters;
    Ok(if took { mutex.take(me) } else { WAIT_TIMEOUT })
}

/// 待ったまま終わったスレッドを、待つスレッドの数から除く。
///
/// # 契約
/// - 拒む: 待つスレッドの数が 0 なら `state` の失敗
/// - 後: `key` の mutex を待つスレッドの数が一つ減る @test(sake::guests mutex::the_default_host_matches_windows)
/// - 変える: kernel32
/// - 失敗: 何も変えない
pub(in crate::win) fn left_waiting(kernel32: &mut Kernel32, key: MutexKey) -> Result<(), End> {
    if let Some(mutex) = kernel32.mutexes.table.get_mut(&key) {
        mutex.waiters = mutex.waiters.checked_sub(1).ok_or(state("mutex を待つスレッドの数"))?;
    }
    Ok(())
}

/// 終わったスレッドが持っていた mutex を捨てる。
///
/// # 契約
/// - 拒む: 合図を変えられなければ止まる
/// - 後: スレッド `id` が持っていた mutex は持ち主が無くなり、捨てられた印が立ち、`alive` なら合図が 1 になる (プロセスごと終わったなら [`Mutexes::owner_ended`] が 1 にする) @test(sake::guests mutex::the_default_host_matches_windows)
/// - 変える: env, kernel32
/// - 失敗: 変えうる env, kernel32 — 合図を変えられなければ途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表から外すだけ)
pub(in crate::win) fn thread_exited(kernel32: &mut Kernel32, process: kome::ProcessId, env: &mut Env<'_>, id: u32, alive: bool) -> Result<(), End> {
    let Mutexes { table, orphans, .. } = &mut kernel32.mutexes;
    for (key, mutex) in table.iter_mut().filter(|(_, mutex)| mutex.owner == Some(id)) {
        mutex.owner = None;
        mutex.recursion = 0;
        mutex.abandoned = true;
        if alive {
            env.kernel.signal(process, mutex.signal, SignalOp::Add(1))?;
        } else {
            orphans.push(*key);
        }
    }
    Ok(())
}

/// 最後のハンドルの閉じた mutex の状態を消す。
///
/// # 契約
/// - 前: `key` の最後のハンドルを閉じた @caller
/// - 拒む: 待っているスレッドのある mutex の最後のハンドルを閉じることは止める。状態が無ければ `state` の失敗
/// - 後: `key` の状態は無い @test(sake::guests mutex::the_default_host_matches_windows)
/// - 変える: kernel32
/// - 失敗: 何も変えない
pub(super) fn forget(kernel32: &mut Kernel32, key: MutexKey) -> Result<(), End> {
    let mutex = kernel32.mutexes.table.get(&key).ok_or(state("閉じる mutex の状態が無い"))?;
    if mutex.waiters != 0 {
        return Err(unsupported("CloseHandle", Kernel32Case::CloseWaitedMutex));
    }
    kernel32.mutexes.table.remove(&key);
    Ok(())
}

#[cfg(kani)]
mod proofs;

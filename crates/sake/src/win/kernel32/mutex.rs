//! mutex (kernel32 の `CreateMutexA`・`OpenMutexA`・`ReleaseMutex` と、mutex の `WaitForSingleObject`)。
//!
//! 名前つきの mutex はイベントと共有する名前空間 ([`crate::win::kernel32::objects`]) から引き、同じ名前の `CreateMutexA` と `OpenMutexA` は同じ mutex の別のハンドルを返す。
//! 最後のハンドルを閉じると mutex と名前が消える。名前は大文字と小文字を区別し、開く権利はハンドルの
//! 使い方を変えない (SYNCHRONIZE だけのハンドルでも放せる、guest/namedmutex.golden)。
//!
//! 持ち主 (スレッド ID) と重ねて持った数をホストが持ち、kome の合図 (取ると消える、上限 1) は
//! 持ち主が無いときだけ 1 にする。持ち主が待ち直すと数を重ねて直ぐに戻り、他のスレッドは合図を待つ。
//! 合図を取ったスレッドが持ち主になる。持ったまま終わったスレッドの mutex は捨てられ (持ち主を外して
//! 合図を 1 にする)、次に持つスレッドへ一度だけ WAIT_ABANDONED を返す (guest/mutex.golden)。

use crate::guest::Va;
use crate::win::args::{AccessMask, Bool32};
use crate::win::cases::Kernel32Case;
use std::collections::BTreeMap;

use kome::{Deadline, Interruptible, ObjectId, Resource, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitOutcome, WaitStart};

use crate::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::kernel32::objects::{self, Closed, Name, Shared};
use crate::win::error::{WAIT_ABANDONED, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT, WinError};
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::sync::caller;
use crate::win::{Env, Pending, Reply, state};
use crate::end::{End, or_limit};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// mutex の関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "CreateMutexA", typed create_mutex_a),
    api!(Kernel32, "CreateMutexW", typed create_mutex_w),
    api!(Kernel32, "OpenMutexA", typed open_mutex_a),
    api!(Kernel32, "OpenMutexW", typed open_mutex_w),
    api!(Kernel32, "ReleaseMutex", typed release_mutex),
];

/// mutex を引く鍵 (作った順の番号)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MutexKey(u32);

/// 一つの mutex。
#[derive(Debug)]
pub(in crate::win) struct Mutex {
    /// 持ち主が無いときだけ 1 の合図。
    signal: ObjectId,
    /// 持ち主のスレッド ID。
    owner: Option<u32>,
    /// 持ち主が持った回数。
    recursion: u32,
    /// 持ち主が持ったまま終わり、まだ誰も持っていない。
    abandoned: bool,
    /// 合図を待っているスレッドの数。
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
    #[flux_rs::spec(fn(&mut Self, u32) -> u32)]
    const fn take(&mut self, me: u32) -> u32 {
        self.owner = Some(me);
        self.recursion = 1;
        if core::mem::replace(&mut self.abandoned, false) { WAIT_ABANDONED } else { WAIT_OBJECT_0 }
    }
}

/// プロセスの mutex。名前とハンドルの数は [`Objects`](crate::win::kernel32::objects::Objects) が持つ。
#[derive(Debug, Default)]
pub(in crate::win) struct Mutexes {
    pub(in crate::win) table: BTreeMap<MutexKey, Mutex>,
    next: u32,
}

/// 名前で引いた mutex `key` の新しいハンドルを作る。
///
/// # 契約
/// - 前: `key` の mutex は開いている @caller
/// - 拒む: ハンドルが尽きれば `Limit`、登録が無ければ `state` の失敗
/// - 後: `key` の新しいハンドルで、ハンドルの数が一つ増える @test(sake::guests namedmutex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを入れた後で数えられなければ止まる
pub(super) fn another_handle(ctx: &mut Ctx<'_, '_, Kernel32>, key: MutexKey) -> Result<Handle, End> {
    // 合図はハンドルごとに保持する (別のプロセスが開いた mutex は、作ったプロセスが終わっても残る)。
    let process = ctx.process();
    let signal = ctx.dll().mutexes.table.get(&key).ok_or(state("開く mutex の状態が無い"))?.signal;
    ctx.env().kernel.retain_object(process, signal)?;
    let handle = held_handle(ctx, key, signal)?;
    ctx.dll_mut().objects.opened(Shared::Mutex(key))?;
    Ok(handle)
}

/// 保持した合図 `signal` の mutex `key` のハンドルを表に入れる。
///
/// # 契約
/// - 前: `signal` はこのハンドルの分を保持している @caller
/// - 拒む: ハンドルが尽きれば保持を放してから `Limit`
/// - 後: 新しいハンドル @test(sake::guests namedmutex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 保持を放してから止まる
fn held_handle(ctx: &mut Ctx<'_, '_, Kernel32>, key: MutexKey, signal: kome::ObjectId) -> Result<Handle, End> {
    let process = ctx.process();
    let Some(handle) = ctx.parts().1.handles.insert(Object::Mutex(key)) else {
        ctx.env().kernel.release_object(process, signal)?;
        return Err(End::Limit(Resource::HostMemory));
    };
    Ok(handle)
}

/// mutex を作る (A 版と W 版、名前 `name` は読んだもの)。
///
/// # 契約
/// - 拒む: セキュリティ属性の指定は止める
/// - 後: 同じ名前の mutex があればその mutex の新しいハンドルで最後のエラーは ERROR_ALREADY_EXISTS (`owned` は見ない)。同じ名前のイベントかセマフォがあれば ERROR_INVALID_HANDLE で 0。無ければ持ち主の無い mutex か、`owned` なら呼び出したスレッドが一度持つ mutex のハンドルで最後のエラーは 0。NULL と空の名前は名前の無い mutex @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests namedmutex::the_default_host_matches_windows) @test(sake::guests mutexw::the_default_host_matches_windows) @test(sake::guests semname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を作れなければ ERROR_NO_SYSTEM_RESOURCES と 0
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, u32, Name) -> Result<Reply, End>)]
fn create_mutex(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, security: u32, owned: u32, name: Name) -> Result<Reply, End> {
    let process = ctx.process();
    if security != 0 {
        return Err(unsupported(api, Kernel32Case::SecurityAttributesGiven));
    }
    let name = name.given(api)?;
    match name.as_ref().and_then(|name| ctx.dll().objects.find(name)) {
        Some(Shared::Mutex(key)) => {
            let handle = another_handle(ctx, key)?;
            ctx.set_last_error(WinError::ALREADY_EXISTS)?;
            return Ok(Reply::Return(handle.0));
        }
        Some(Shared::Event(_) | Shared::Semaphore(_) | Shared::Section(_)) => return ctx.fail(WinError::INVALID_HANDLE, 0),
        None => {}
    }
    let owner = if owned != 0 { Some(caller(ctx, ctx.thread())?) } else { None };
    let spec = SignalSpec::new(SignalMode::Consume, 1).starting_at(u64::from(owner.is_none()));
    let Ok(signal) = or_limit(ctx.env().kernel.create_object(process, spec))? else { return ctx.fail(WinError::NO_SYSTEM_RESOURCES, 0) };
    let key = MutexKey(ctx.dll().mutexes.next);
    let Some(next) = ctx.dll().mutexes.next.checked_add(1) else {
        ctx.env().kernel.release_object(process, signal)?;
        return Err(End::Limit(Resource::HostMemory));
    };
    let handle = held_handle(ctx, key, signal)?;
    ctx.dll_mut().mutexes.next = next;
    let recursion = u32::from(owner.is_some());
    ctx.dll_mut().objects.insert(Shared::Mutex(key), name)?;
    ctx.dll_mut().mutexes.table.insert(key, Mutex { signal, owner, recursion, abandoned: false, waiters: 0 });
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(handle.0))
}

/// MUTEX_ALL_ACCESS・SYNCHRONIZE・SYNCHRONIZE|MUTEX_MODIFY_STATE (Windows で測った、0 以外の開く権利)。
const ACCESS: [u32; 3] = [0x001F_0001, 0x0010_0000, 0x0010_0001];

/// 名前つきの mutex を開く (A 版と W 版、名前 `name` は読んだもの)。
///
/// # 契約
/// - 拒む: 測っていない権利 (ACCESS と 0 の他)、0 と 1 の他の継承の印、権利 0 か継承する印と空の名前・イベントの名前の組、権利 0 と継承する印の組は止める
/// - 後: 名前の mutex があれば新しいハンドル (最後のエラーは変えない)。イベントかセマフォの名前は ERROR_INVALID_HANDLE、権利 0 なら ERROR_ACCESS_DENIED、無い名前は (権利 0 でも継承する印でも) ERROR_FILE_NOT_FOUND、NULL の名前は (継承する印でも) ERROR_INVALID_PARAMETER、空の名前は ERROR_INVALID_HANDLE で NULL @test(sake::guests namedmutex::the_default_host_matches_windows) @test(sake::guests mutexw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, u32, Name) -> Result<Reply, End>)]
fn open_mutex(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, access: u32, inherit: u32, name: Name) -> Result<Reply, End> {
    if access != 0 && !ACCESS.contains(&access) {
        return Err(unsupported(api, Kernel32Case::UnmeasuredRights));
    }
    if inherit > 1 {
        return Err(unsupported(api, Kernel32Case::InheritFlagNotZeroOrOne));
    }
    if access == 0 && inherit != 0 {
        return Err(unsupported(api, Kernel32Case::ZeroRightsAndInherit));
    }
    let usual = access != 0 && inherit == 0;
    let error = match name {
        Name::Null => WinError::INVALID_PARAMETER,
        Name::Empty => WinError::INVALID_HANDLE,
        Name::MissingDirectory => return Err(unsupported(api, Kernel32Case::NameWithBackslash)),
        Name::Text(text) => match ctx.dll().objects.find(&text) {
            None => WinError::FILE_NOT_FOUND,
            Some(Shared::Event(_) | Shared::Semaphore(_) | Shared::Section(_)) => WinError::INVALID_HANDLE,
            Some(Shared::Mutex(_)) if access == 0 => WinError::ACCESS_DENIED,
            Some(Shared::Mutex(key)) => return Ok(Reply::Return(another_handle(ctx, key)?.0)),
        },
    };
    // 権利 0 か継承する印でも、無い名前と NULL の名前は同じ誤り (guest/namedmutex.golden の open.missing_*・open.null_inherit)。
    let measured = matches!(error, WinError::ACCESS_DENIED | WinError::FILE_NOT_FOUND | WinError::INVALID_PARAMETER);
    if !usual && !measured {
        return Err(unsupported(api, Kernel32Case::ZeroRightsOrInheritWithEmptyOrEvent));
    }
    ctx.fail(error, 0)
}

/// `CreateMutexA`。
///
/// # 契約
/// - 拒む: `read_name` の拒む名前と [`create_mutex`] の拒むもの
/// - 後: 既定の ANSI コードページの名前の [`create_mutex`] の答え @test(sake::guests namedmutex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create_mutex`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Bool32, Va)) -> Result<Reply, End>)]
fn create_mutex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, owned, name): (Va, Bool32, Va)) -> Result<Reply, End> {
    const API: &str = "CreateMutexA";
    let name = objects::read_name(ctx, API, name.get())?;
    create_mutex(ctx, API, security.get(), owned.0, name)
}

/// `CreateMutexW`。
///
/// # 契約
/// - 拒む: `read_name_wide` の拒む名前と [`create_mutex`] の拒むもの
/// - 後: UTF-16 の名前の [`create_mutex`] の答え (A 版の同じ名前と同じ mutex) @test(sake::guests mutexw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create_mutex`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Bool32, Va)) -> Result<Reply, End>)]
fn create_mutex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, owned, name): (Va, Bool32, Va)) -> Result<Reply, End> {
    const API: &str = "CreateMutexW";
    let name = objects::read_name_wide(ctx, API, name.get())?;
    create_mutex(ctx, API, security.get(), owned.0, name)
}

/// `OpenMutexA`。
///
/// # 契約
/// - 拒む: `read_name` の拒む名前と [`open_mutex`] の拒むもの
/// - 後: 既定の ANSI コードページの名前の [`open_mutex`] の答え @test(sake::guests namedmutex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`open_mutex`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, Va)) -> Result<Reply, End>)]
fn open_mutex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, Va)) -> Result<Reply, End> {
    const API: &str = "OpenMutexA";
    let name = objects::read_name(ctx, API, name.get())?;
    open_mutex(ctx, API, access.0, inherit.0, name)
}

/// `OpenMutexW`。
///
/// # 契約
/// - 拒む: `read_name_wide` の拒む名前と [`open_mutex`] の拒むもの
/// - 後: UTF-16 の名前の [`open_mutex`] の答え @test(sake::guests mutexw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`open_mutex`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, Va)) -> Result<Reply, End>)]
fn open_mutex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, Va)) -> Result<Reply, End> {
    const API: &str = "OpenMutexW";
    let name = objects::read_name_wide(ctx, API, name.get())?;
    open_mutex(ctx, API, access.0, inherit.0, name)
}

/// 一度放す。
///
/// # 契約
/// - 拒む: 現在のプロセスとスレッドの疑似ハンドルは止める
/// - 後: 持ち主なら数を一つ減らして TRUE (0 になれば持ち主を外して合図を 1 にする)。持ち主でなければ ERROR_NOT_OWNER、mutex でないハンドルは ERROR_INVALID_HANDLE で FALSE @test(sake::guests mutex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を変えられなければ止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn release_mutex(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    let process = ctx.process();
    pseudo("ReleaseMutex", handle.0)?;
    let Some(Object::Mutex(key)) = ctx.core().handles.get(handle) else {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    };
    let me = caller(ctx, ctx.thread())?;
    let mutex = ctx.dll_mut().mutexes.table.get_mut(&key).ok_or(state("mutex のハンドルに状態が無い"))?;
    if mutex.owner != Some(me) {
        return ctx.fail(WinError::NOT_OWNER, FALSE);
    }
    mutex.recursion = mutex.recursion.checked_sub(1).ok_or(state("mutex を持った回数"))?;
    if mutex.recursion == 0 {
        mutex.owner = None;
        let signal = mutex.signal;
        ctx.env().kernel.signal(process, signal, SignalOp::Add(1))?;
    }
    Ok(Reply::Return(TRUE))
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
#[flux_rs::spec(fn(&mut Kernel32, MutexKey, u32) -> Result<u32, End>)]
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
pub(in crate::win) fn wait(ctx: &mut Ctx<'_, '_, Kernel32>, key: MutexKey, deadline: Deadline) -> Result<Reply, End> {
    let thread = ctx.thread();
    let me = caller(ctx, ctx.thread())?;
    if holds(ctx.dll(), key, me)? {
        hold_again(ctx.dll_mut(), "WaitForSingleObject", key)?;
        return Ok(Reply::Return(WAIT_OBJECT_0));
    }
    let signal = signal_of(ctx.dll(), key)?;
    match or_limit(ctx.env().kernel.wait(thread, &[signal], WaitMode::Any, deadline, Interruptible::No))? {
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
/// - 後: スレッド `id` が持っていた mutex は持ち主が無くなり、捨てられた印が立ち、`alive` なら合図が 1 になる @test(sake::guests mutex::the_default_host_matches_windows)
/// - 変える: env, kernel32
/// - 失敗: 変えうる env, kernel32 — 合図を変えられなければ途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表から外すだけ)
#[flux_rs::spec(fn(&mut Kernel32, kome::ProcessId, &mut Env, u32, bool) -> Result<(), End>)]
pub(in crate::win) fn thread_exited(kernel32: &mut Kernel32, process: kome::ProcessId, env: &mut Env<'_>, id: u32, alive: bool) -> Result<(), End> {
    for mutex in kernel32.mutexes.table.values_mut().filter(|mutex| mutex.owner == Some(id)) {
        mutex.owner = None;
        mutex.recursion = 0;
        mutex.abandoned = true;
        if alive {
            env.kernel.signal(process, mutex.signal, SignalOp::Add(1))?;
        }
    }
    Ok(())
}

/// mutex のハンドルを閉じる (最後のハンドルなら mutex と名前も消える)。
///
/// # 契約
/// - 前: `key` のハンドルは表から外した @caller
/// - 拒む: 待っているスレッドのある mutex の最後のハンドルを閉じることは止める
/// - 後: ハンドルの分の合図の保持を放し、ハンドルの数が一つ減る。0 になれば mutex の状態と名前が無くなる (合図はハンドルごとに保持する) @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests namedmutex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を手放せなければ止まる
pub(in crate::win) fn close(ctx: &mut Ctx<'_, '_, Kernel32>, key: MutexKey) -> Result<(), End> {
    let process = ctx.process();
    let mutex = ctx.dll().mutexes.table.get(&key).ok_or(state("閉じる mutex の状態が無い"))?;
    let (signal, waiters) = (mutex.signal, mutex.waiters);
    match ctx.dll_mut().objects.closed(Shared::Mutex(key))? {
        Closed::Open => {}
        Closed::Last => {
            if waiters != 0 {
                return Err(unsupported("CloseHandle", Kernel32Case::CloseWaitedMutex));
            }
            ctx.dll_mut().mutexes.table.remove(&key);
        }
    }
    // 合図はハンドルごとに保持したので、閉じたハンドルの分を放す。
    ctx.env().kernel.release_object(process, signal)?;
    Ok(())
}

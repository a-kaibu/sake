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

use std::collections::BTreeMap;

use kome::{Deadline, Interruptible, ObjectId, Resource, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitOutcome, WaitStart};

use crate::win::api::{Api, At, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::kernel32::objects::{self, Closed, Name, Shared};
use crate::win::error::{WAIT_ABANDONED, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT, WinError};
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::sync::caller;
use crate::win::{Env, Pending, Reply, Windows, state};
use crate::end::{End, or_limit};

/// mutex の関数。
pub static APIS: [Api; 3] = [
    api!("kernel32", "CreateMutexA", create_mutex_a),
    api!("kernel32", "OpenMutexA", open_mutex_a),
    api!("kernel32", "ReleaseMutex", release_mutex),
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
    /// - 後: 持ち主は `me`、数は 1、捨てられた印は消え、印が立っていれば WAIT_ABANDONED、でなければ WAIT_OBJECT_0 @test(sake::mutex mutex::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    fn take(&mut self, me: u32) -> u32 {
        self.owner = Some(me);
        self.recursion = 1;
        if core::mem::replace(&mut self.abandoned, false) { WAIT_ABANDONED } else { WAIT_OBJECT_0 }
    }
}

/// プロセスの mutex。名前とハンドルの数は [`Objects`](crate::win::kernel32::objects::Objects) が持つ。
#[derive(Debug, Default)]
pub(in crate::win) struct Mutexes {
    table: BTreeMap<MutexKey, Mutex>,
    next: u32,
}

/// 名前で引いた mutex `key` の新しいハンドルを作る。
///
/// # 契約
/// - 前: `key` の mutex は開いている @caller
/// - 拒む: ハンドルが尽きれば `Limit`、登録が無ければ `state` の失敗
/// - 後: `key` の新しいハンドルで、ハンドルの数が一つ増える @test(sake::namedmutex namedmutex::the_default_host_matches_windows)
/// - 変える: win
/// - 失敗: 変えうる win — ハンドルを入れた後で数えられなければ止まる
fn another_handle(win: &mut Windows, key: MutexKey) -> Result<Handle, End> {
    let handle = win.core.handles.insert(Object::Mutex(key)).ok_or(End::Limit(Resource::HostMemory))?;
    win.kernel32.objects.opened(Shared::Mutex(key))?;
    Ok(handle)
}

/// mutex を作る。
///
/// # 契約
/// - 前: なし
/// - 拒む: セキュリティ属性の指定と `read_name` の拒む名前は止める
/// - 後: 同じ名前の mutex があればその mutex の新しいハンドルで最後のエラーは ERROR_ALREADY_EXISTS (`owned` は見ない)。同じ名前のイベントがあれば ERROR_INVALID_HANDLE で 0。無ければ持ち主の無い mutex か、`owned` なら呼び出したスレッドが一度持つ mutex のハンドルで最後のエラーは 0。NULL と空の名前は名前の無い mutex @test(sake::mutex mutex::the_default_host_matches_windows) @test(sake::namedmutex namedmutex::the_default_host_matches_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 合図を作れなければ ERROR_NO_SYSTEM_RESOURCES と 0
fn create_mutex_a(win: &mut Windows, env: &mut Env<'_>, at: At, [security, owned, name]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "CreateMutexA";
    if security != 0 {
        return Err(unsupported(API, "セキュリティ属性の指定"));
    }
    let name = objects::read_name(win, env, API, name)?.given();
    match name.as_ref().and_then(|name| win.kernel32.objects.find(name)) {
        Some(Shared::Mutex(key)) => {
            let handle = another_handle(win, key)?;
            win.set_last_error(env, at.thread, WinError::ALREADY_EXISTS)?;
            return Ok(Reply::Return(handle.0));
        }
        Some(Shared::Event(_)) => return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0),
        None => {}
    }
    let owner = if owned != 0 { Some(caller(win, at.thread)?) } else { None };
    let spec = SignalSpec::new(SignalMode::Consume, 1).starting_at(u64::from(owner.is_none()));
    let signal = match or_limit(env.kernel.create_object(win.core.process, spec))? {
        Ok(signal) => signal,
        Err(_) => return win.fail(env, at.thread, WinError::NO_SYSTEM_RESOURCES, 0),
    };
    let key = MutexKey(win.kernel32.mutexes.next);
    let Some(next) = win.kernel32.mutexes.next.checked_add(1) else {
        env.kernel.release_object(win.core.process, signal)?;
        return Err(End::Limit(Resource::HostMemory));
    };
    let Some(handle) = win.core.handles.insert(Object::Mutex(key)) else {
        env.kernel.release_object(win.core.process, signal)?;
        return Err(End::Limit(Resource::HostMemory));
    };
    win.kernel32.mutexes.next = next;
    let recursion = u32::from(owner.is_some());
    win.kernel32.objects.insert(Shared::Mutex(key), name)?;
    win.kernel32.mutexes.table.insert(key, Mutex { signal, owner, recursion, abandoned: false, waiters: 0 });
    win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    Ok(Reply::Return(handle.0))
}

/// MUTEX_ALL_ACCESS・SYNCHRONIZE・SYNCHRONIZE|MUTEX_MODIFY_STATE (Windows で測った、0 以外の開く権利)。
const ACCESS: [u32; 3] = [0x001F_0001, 0x0010_0000, 0x0010_0001];

/// 名前つきの mutex を開く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 測っていない権利 (ACCESS と 0 の他)、0 と 1 の他の継承の印、`read_name` の拒む名前、権利 0 か継承する印と開けない名前の組、権利 0 と継承する印の組は止める
/// - 後: 名前の mutex があれば新しいハンドル (最後のエラーは変えない)。イベントの名前は ERROR_INVALID_HANDLE、権利 0 なら ERROR_ACCESS_DENIED、無い名前は ERROR_FILE_NOT_FOUND、NULL の名前は ERROR_INVALID_PARAMETER、空の名前は ERROR_INVALID_HANDLE で NULL @test(sake::namedmutex namedmutex::the_default_host_matches_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 最後のエラーを書く途中で止まる
fn open_mutex_a(win: &mut Windows, env: &mut Env<'_>, at: At, [access, inherit, name]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "OpenMutexA";
    if access != 0 && !ACCESS.contains(&access) {
        return Err(unsupported(API, "測っていない権利"));
    }
    if inherit > 1 {
        return Err(unsupported(API, "0 と 1 の他の継承の印"));
    }
    if access == 0 && inherit != 0 {
        return Err(unsupported(API, "権利 0 と継承する印の組"));
    }
    let usual = access != 0 && inherit == 0;
    let error = match objects::read_name(win, env, API, name)? {
        Name::Null => WinError::INVALID_PARAMETER,
        Name::Empty => WinError::INVALID_HANDLE,
        Name::Text(text) => match win.kernel32.objects.find(&text) {
            None => WinError::FILE_NOT_FOUND,
            Some(Shared::Event(_)) => WinError::INVALID_HANDLE,
            Some(Shared::Mutex(_)) if access == 0 => WinError::ACCESS_DENIED,
            Some(Shared::Mutex(key)) => return Ok(Reply::Return(another_handle(win, key)?.0)),
        },
    };
    if !usual && error != WinError::ACCESS_DENIED {
        return Err(unsupported(API, "権利 0 か継承する印と開けない名前の組"));
    }
    win.fail(env, at.thread, error, 0)
}

/// 一度放す。
///
/// # 契約
/// - 前: なし
/// - 拒む: 現在のプロセスとスレッドの疑似ハンドルは止める
/// - 後: 持ち主なら数を一つ減らして TRUE (0 になれば持ち主を外して合図を 1 にする)。持ち主でなければ ERROR_NOT_OWNER、mutex でないハンドルは ERROR_INVALID_HANDLE で FALSE @test(sake::mutex mutex::the_default_host_matches_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 合図を変えられなければ止まる
fn release_mutex(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    pseudo("ReleaseMutex", handle)?;
    let Some(Object::Mutex(key)) = win.core.handles.get(Handle(handle)) else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE);
    };
    let me = caller(win, at.thread)?;
    let mutex = win.kernel32.mutexes.table.get_mut(&key).ok_or(state("mutex のハンドルに状態が無い"))?;
    if mutex.owner != Some(me) {
        return win.fail(env, at.thread, WinError::NOT_OWNER, FALSE);
    }
    mutex.recursion = mutex.recursion.checked_sub(1).ok_or(state("mutex を持った回数"))?;
    if mutex.recursion == 0 {
        mutex.owner = None;
        let signal = mutex.signal;
        env.kernel.signal(win.core.process, signal, SignalOp::Add(1))?;
    }
    Ok(Reply::Return(TRUE))
}

/// mutex を待つ。
///
/// # 契約
/// - 前: `key` は開いているハンドルの mutex @caller
/// - 拒む: mutex の状態が無ければ `state` の失敗、2^32 回重ねて持つことは止める
/// - 後: 持ち主なら数を重ねて WAIT_OBJECT_0。合図を取れれば持ち主になって WAIT_OBJECT_0 か WAIT_ABANDONED。取れなければ期限まで待つ。最後のエラーは変えない @test(sake::mutex mutex::the_default_host_matches_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 待機を登録できなければ ERROR_NO_SYSTEM_RESOURCES と WAIT_FAILED
pub(in crate::win) fn wait(win: &mut Windows, env: &mut Env<'_>, at: At, key: MutexKey, deadline: Deadline) -> Result<Reply, End> {
    let me = caller(win, at.thread)?;
    let mutex = win.kernel32.mutexes.table.get_mut(&key).ok_or(state("mutex のハンドルに状態が無い"))?;
    if mutex.owner == Some(me) {
        mutex.recursion = mutex.recursion.checked_add(1).ok_or(unsupported("WaitForSingleObject", "mutex を 2^32 回重ねて持つ"))?;
        return Ok(Reply::Return(WAIT_OBJECT_0));
    }
    let signal = mutex.signal;
    match or_limit(env.kernel.wait(at.thread, &[signal], WaitMode::Any, deadline, Interruptible::No))? {
        Ok(WaitStart::Done(WaitOutcome::TimedOut)) => Ok(Reply::Return(WAIT_TIMEOUT)),
        Ok(WaitStart::Done(_)) => {
            let mutex = win.kernel32.mutexes.table.get_mut(&key).ok_or(state("待った mutex の状態が無い"))?;
            Ok(Reply::Return(mutex.take(me)))
        }
        Ok(WaitStart::Blocked) => {
            let mutex = win.kernel32.mutexes.table.get_mut(&key).ok_or(state("mutex の状態が無い"))?;
            mutex.waiters = mutex.waiters.checked_add(1).ok_or(state("mutex を待つスレッドの数"))?;
            Ok(Reply::Block(Pending::Mutex { key }))
        }
        Err(_) => win.fail(env, at.thread, WinError::NO_SYSTEM_RESOURCES, WAIT_FAILED),
    }
}

/// 待っていたスレッドの待機が解けた。
///
/// # 契約
/// - 前: `thread` は `key` の mutex を待っていた @caller
/// - 拒む: 中断は状態の誤り
/// - 後: 合図を取れば持ち主になって WAIT_OBJECT_0 か WAIT_ABANDONED、時間切れなら WAIT_TIMEOUT @test(sake::mutex mutex::the_default_host_matches_windows)
/// - 変える: win
/// - 失敗: 何も変えない
pub(in crate::win) fn woken(win: &mut Windows, thread: ThreadId, key: MutexKey, outcome: WaitOutcome) -> Result<u32, End> {
    let me = caller(win, thread)?;
    let mutex = win.kernel32.mutexes.table.get_mut(&key).ok_or(state("待った mutex の状態が無い"))?;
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
/// - 前: なし
/// - 拒む: 待つスレッドの数が 0 なら `state` の失敗
/// - 後: `key` の mutex を待つスレッドの数が一つ減る @test(sake::mutex mutex::the_default_host_matches_windows)
/// - 変える: win
/// - 失敗: 何も変えない
pub(in crate::win) fn left_waiting(win: &mut Windows, key: MutexKey) -> Result<(), End> {
    if let Some(mutex) = win.kernel32.mutexes.table.get_mut(&key) {
        mutex.waiters = mutex.waiters.checked_sub(1).ok_or(state("mutex を待つスレッドの数"))?;
    }
    Ok(())
}

/// 終わったスレッドが持っていた mutex を捨てる。
///
/// # 契約
/// - 前: なし
/// - 拒む: 合図を変えられなければ止まる
/// - 後: スレッド `id` が持っていた mutex は持ち主が無くなり、捨てられた印が立ち、`alive` なら合図が 1 になる @test(sake::mutex mutex::the_default_host_matches_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 合図を変えられなければ途中で止まる
pub(in crate::win) fn thread_exited(win: &mut Windows, env: &mut Env<'_>, id: u32, alive: bool) -> Result<(), End> {
    for mutex in win.kernel32.mutexes.table.values_mut().filter(|mutex| mutex.owner == Some(id)) {
        mutex.owner = None;
        mutex.recursion = 0;
        mutex.abandoned = true;
        if alive {
            env.kernel.signal(win.core.process, mutex.signal, SignalOp::Add(1))?;
        }
    }
    Ok(())
}

/// mutex のハンドルを閉じる (最後のハンドルなら mutex と名前も消える)。
///
/// # 契約
/// - 前: `key` のハンドルは表から外した @caller
/// - 拒む: 待っているスレッドのある mutex の最後のハンドルを閉じることは止める
/// - 後: ハンドルの数が一つ減り、0 になれば mutex の状態と名前と合図が無くなる @test(sake::mutex mutex::the_default_host_matches_windows) @test(sake::namedmutex namedmutex::the_default_host_matches_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 合図を手放せなければ止まる
pub(in crate::win) fn close(win: &mut Windows, env: &mut Env<'_>, key: MutexKey) -> Result<(), End> {
    match win.kernel32.objects.closed(Shared::Mutex(key))? {
        Closed::Open => Ok(()),
        Closed::Last => {
            let mutex = win.kernel32.mutexes.table.remove(&key).ok_or(state("閉じる mutex の状態が無い"))?;
            if mutex.waiters != 0 {
                return Err(unsupported("CloseHandle", "スレッドが待っている mutex を閉じる"));
            }
            env.kernel.release_object(win.core.process, mutex.signal)?;
            Ok(())
        }
    }
}

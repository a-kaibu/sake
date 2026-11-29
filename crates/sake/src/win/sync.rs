//! クリティカルセクション (kernel32 の `InitializeCriticalSection` などの族)。
//!
//! 所有の状態 (持ち主、再入の数、待っているスレッドの数) はホストが持ち、ゲストの
//! `RTL_CRITICAL_SECTION` の欄 (LockCount・RecursionCount・OwningThread) へ、変わるたびに
//! Windows (Vista 以降) と同じ形で書き写す (一度でもスレッドが待ったセクションは LockSemaphore も -1)。待つスレッドは、セクションごとの自動で戻る
//! 合図を待つ。抜けるときに待つスレッドがあれば一つを起こし、起きたスレッドは入り直す
//! (Windows と同じく、起こしたスレッドへ所有を渡さない)。

use kome::{Deadline, Interruptible, ObjectId, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitOutcome, WaitStart};

use super::api::{Api, At, FALSE, TRUE, api, unsupported};
use super::{Env, Pending, Reply, Windows, access_violation, state};
use crate::end::{End, or_limit};
use crate::guest::Va;
use kome::Resource;

/// クリティカルセクションの関数。
pub static APIS: [Api; 5] = [
    api!("kernel32", "InitializeCriticalSection", initialize_critical_section, 1),
    api!("kernel32", "DeleteCriticalSection", delete_critical_section, 1),
    api!("kernel32", "EnterCriticalSection", enter_critical_section, 1),
    api!("kernel32", "TryEnterCriticalSection", try_enter_critical_section, 1),
    api!("kernel32", "LeaveCriticalSection", leave_critical_section, 1),
];

/// `RTL_CRITICAL_SECTION` の欄の位置。
const DEBUG_INFO: u32 = 0;
const LOCK_COUNT: u32 = 4;
const RECURSION_COUNT: u32 = 8;
const OWNING_THREAD: u32 = 12;
const LOCK_SEMAPHORE: u32 = 16;
const SPIN_COUNT: u32 = 20;
/// 構造の大きさ。
const SECTION_LEN: usize = 24;

/// Windows 8 以降の `InitializeCriticalSection` が置く値。DebugInfo は「記録なし」の印 (-1)。
const NO_DEBUG_INFO: u32 = 0xFFFF_FFFF;
/// 一度でもスレッドが待ったセクションの LockSemaphore。
const CONTENDED: u32 = 0xFFFF_FFFF;
/// 回る回数の欄 (既定の初期化が置く、回る回数を動的に決める印と回数)。
const DEFAULT_SPIN: u32 = 0x0200_07D0;

/// LockCount の下位 2 ビット: 0 ビット目が 1 なら持ち主が無く、1 ビット目が 1 なら起こした
/// スレッドが無い。残りのビットは待つスレッドの数の 1 の補数を 4 倍した値。
const UNLOCKED_BIT: u32 = 1;
const NONE_WOKEN_BIT: u32 = 2;

/// 一つのクリティカルセクション。
#[derive(Debug)]
pub(super) struct Section {
    /// 持ち主のスレッド ID。
    owner: Option<u32>,
    /// 持ち主が入った回数。
    recursion: u32,
    /// 合図を待っているスレッドの数。
    waiters: u32,
    /// 抜けたときに起こしたスレッドが、まだ入り直していない。
    woken: bool,
    /// 一度でもスレッドが待った (Windows はそれ以後 LockSemaphore を -1 にしておく)。
    contended: bool,
    /// 待つスレッドを起こす合図。
    wake: ObjectId,
}

impl Section {
    /// ゲストの LockCount の欄の値。
    fn lock_count(&self) -> u32 {
        let unlocked = if self.owner.is_none() { UNLOCKED_BIT } else { 0 };
        let none_woken = if self.woken { 0 } else { NONE_WOKEN_BIT };
        ((!self.waiters) << 2) | none_woken | unlocked
    }
}

/// 呼んだスレッドの Windows のスレッド ID。
pub(super) fn caller(win: &Windows, thread: ThreadId) -> Result<u32, End> {
    win.threads.get(&thread).map(|entry| entry.id).ok_or(state("スレッドの状態が無い"))
}

/// 状態をゲストの欄へ書き写す。書けなければアクセス違反の例外。
fn mirror(win: &mut Windows, env: &mut Env<'_>, at: Va, eip: u32) -> Result<Option<Reply>, End> {
    let section = win.sections.get(&at.get()).ok_or(state("クリティカルセクションの状態が無い"))?;
    let fields = [
        (LOCK_COUNT, section.lock_count()),
        (RECURSION_COUNT, section.recursion),
        (OWNING_THREAD, section.owner.unwrap_or(0)),
        (LOCK_SEMAPHORE, if section.contended { CONTENDED } else { 0 }),
    ];
    let written = env.mem(win.process, |mem| fields.iter().try_for_each(|&(offset, value)| mem.write_u32(at.wrapping_add(offset), value)))?;
    Ok(written.err().map(|fault| Reply::Raise(access_violation(eip, fault))))
}

/// 初期化していないクリティカルセクションを渡された。
fn unknown(api: &'static str) -> End {
    unsupported(api, "初期化していないクリティカルセクション")
}

fn initialize_critical_section(win: &mut Windows, env: &mut Env<'_>, at: At, [cs]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "InitializeCriticalSection";
    if win.sections.contains_key(&cs) {
        return Err(unsupported(API, "初期化済みのクリティカルセクションの初期化し直し"));
    }
    let mut image = [0u8; SECTION_LEN];
    for (offset, value) in [(DEBUG_INFO, NO_DEBUG_INFO), (LOCK_COUNT, 0xFFFF_FFFF), (LOCK_SEMAPHORE, 0), (SPIN_COUNT, DEFAULT_SPIN)] {
        let start = usize::try_from(offset).map_err(|_| state("欄の位置"))?;
        let end = start.checked_add(4).ok_or(state("欄の位置"))?;
        image.get_mut(start..end).ok_or(state("欄の位置"))?.copy_from_slice(&value.to_le_bytes());
    }
    let base = Va::new(cs);
    if let Err(fault) = env.mem(win.process, |mem| mem.write(base, &image))? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    let spec = SignalSpec::new(SignalMode::Consume, 1);
    let wake = match or_limit(env.kernel.create_object(win.process, spec))? {
        Ok(object) => object,
        Err(resource) => return Err(End::Limit(resource)),
    };
    win.sections.insert(cs, Section { owner: None, recursion: 0, waiters: 0, woken: false, contended: false, wake });
    Ok(Reply::Return(0))
}

fn delete_critical_section(win: &mut Windows, env: &mut Env<'_>, at: At, [cs]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "DeleteCriticalSection";
    let section = win.sections.get(&cs).ok_or(unknown(API))?;
    if section.waiters != 0 {
        return Err(unsupported(API, "スレッドが待っているクリティカルセクションの削除"));
    }
    if section.owner.is_some_and(|owner| Some(owner) != caller(win, at.thread).ok()) {
        return Err(unsupported(API, "他のスレッドが持つクリティカルセクションの削除"));
    }
    let wake = section.wake;
    win.sections.remove(&cs);
    env.kernel.release_object(win.process, wake)?;
    if let Err(fault) = env.mem(win.process, |mem| mem.write(Va::new(cs), &[0u8; SECTION_LEN]))? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    Ok(Reply::Return(0))
}

/// 入れるなら入る (持ち主が無いか、自分が持ち主)。入れたか。
fn acquire(win: &mut Windows, cs: u32, me: u32) -> Result<bool, End> {
    let section = win.sections.get_mut(&cs).ok_or(state("クリティカルセクションの状態が無い"))?;
    match section.owner {
        None => {
            section.owner = Some(me);
            section.recursion = 1;
            Ok(true)
        }
        Some(owner) if owner == me => {
            section.recursion = section.recursion.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
            Ok(true)
        }
        Some(_) => Ok(false),
    }
}

/// 入る。入れるまで合図を待つ。`retry` は、起こされたスレッドが入り直すとき。
pub(super) fn enter(win: &mut Windows, env: &mut Env<'_>, at: At, cs: u32, retry: bool) -> Result<Reply, End> {
    let me = caller(win, at.thread)?;
    let mut retry = retry;
    loop {
        let section = win.sections.get_mut(&cs).ok_or(unknown("EnterCriticalSection"))?;
        if retry {
            section.waiters = section.waiters.checked_sub(1).ok_or(state("待つスレッドの数"))?;
            section.woken = false;
        }
        if acquire(win, cs, me)? {
            return Ok(mirror(win, env, Va::new(cs), at.eip)?.unwrap_or(Reply::Return(0)));
        }
        let section = win.sections.get_mut(&cs).ok_or(state("クリティカルセクションの状態が無い"))?;
        section.waiters = section.waiters.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
        section.contended = true;
        let wake = section.wake;
        if let Some(raised) = mirror(win, env, Va::new(cs), at.eip)? {
            return Ok(raised);
        }
        match or_limit(env.kernel.wait(at.thread, &[wake], WaitMode::Any, Deadline::Never, Interruptible::No))? {
            Ok(WaitStart::Blocked) => return Ok(Reply::Block(Pending::Section { cs })),
            Ok(WaitStart::Done(WaitOutcome::Signaled { .. })) => retry = true,
            Ok(WaitStart::Done(WaitOutcome::AllSignaled | WaitOutcome::TimedOut | WaitOutcome::Interrupted)) => {
                return Err(state("期限の無い一つの合図の待機が合図以外で解けた"));
            }
            Err(resource) => return Err(End::Limit(resource)),
        }
    }
}

/// 待っていたスレッドが起こされた。入り直す。
pub(super) fn woken(win: &mut Windows, env: &mut Env<'_>, at: At, cs: u32, outcome: WaitOutcome) -> Result<Reply, End> {
    match outcome {
        WaitOutcome::Signaled { .. } => enter(win, env, at, cs, true),
        WaitOutcome::AllSignaled | WaitOutcome::TimedOut | WaitOutcome::Interrupted => {
            Err(state("期限の無い一つの合図の待機が合図以外で解けた"))
        }
    }
}

/// 待ったまま終わったスレッドを、待つスレッドの数から除く。
pub(super) fn abandon(win: &mut Windows, cs: u32) -> Result<(), End> {
    if let Some(section) = win.sections.get_mut(&cs) {
        section.waiters = section.waiters.checked_sub(1).ok_or(state("待つスレッドの数"))?;
    }
    Ok(())
}

fn enter_critical_section(win: &mut Windows, env: &mut Env<'_>, at: At, [cs]: [u32; 1]) -> Result<Reply, End> {
    enter(win, env, at, cs, false)
}

fn try_enter_critical_section(win: &mut Windows, env: &mut Env<'_>, at: At, [cs]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "TryEnterCriticalSection";
    if !win.sections.contains_key(&cs) {
        return Err(unknown(API));
    }
    let me = caller(win, at.thread)?;
    if !acquire(win, cs, me)? {
        return Ok(Reply::Return(FALSE));
    }
    Ok(mirror(win, env, Va::new(cs), at.eip)?.unwrap_or(Reply::Return(TRUE)))
}

fn leave_critical_section(win: &mut Windows, env: &mut Env<'_>, at: At, [cs]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "LeaveCriticalSection";
    let me = caller(win, at.thread)?;
    let section = win.sections.get_mut(&cs).ok_or(unknown(API))?;
    if section.owner != Some(me) {
        return Err(unsupported(API, "持っていないスレッドが抜ける"));
    }
    section.recursion = section.recursion.checked_sub(1).ok_or(state("入った回数"))?;
    if section.recursion == 0 {
        section.owner = None;
        if section.waiters != 0 && !section.woken {
            section.woken = true;
            let wake = section.wake;
            env.kernel.signal(wake, SignalOp::Set(1))?;
        }
    }
    Ok(mirror(win, env, Va::new(cs), at.eip)?.unwrap_or(Reply::Return(0)))
}

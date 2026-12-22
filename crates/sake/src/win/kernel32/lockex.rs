//! 共有と排他の、待つこともできる範囲の錠 (kernel32 の LockFileEx・UnlockFileEx)。
//!
//! 範囲の始まりは OVERLAPPED の位置で、結果は OVERLAPPED の Internal (NTSTATUS) にも書く。LOCKFILE_FAIL_IMMEDIATELY が無ければ、
//! ぶつかる錠が外れるまでスレッドが待つ。待っている錠は、どの錠が外れたときも並んだ順に確かめ、掛けられるものを全て掛ける
//! (Windows 実機 guest/filelockex.golden と guest/overlap.golden)。

use std::collections::VecDeque;

use kome::{Deadline, Interruptible, ObjectId, SignalOp, ThreadId, WaitMode, WaitOutcome, WaitStart};

use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::svc::files::{FileKey, Files, Hold, Span};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::lock::{file_of, unlock, wide};
use crate::win::kernel32::park::signal_of;
use crate::win::env::Env;
use crate::win::{Core, Pending, Reply, state};

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "LockFileEx", lock_file_ex),
    api!(Kernel32, "UnlockFileEx", unlock_file_ex),
];

/// 掛けられなければ待たずに失敗する。
const LOCKFILE_FAIL_IMMEDIATELY: u32 = 1;
/// 排他の錠。
const LOCKFILE_EXCLUSIVE_LOCK: u32 = 2;

/// OVERLAPPED の Internal に書く NTSTATUS。
const STATUS_SUCCESS: u32 = 0;
const STATUS_PENDING: u32 = 0x103;
const STATUS_LOCK_NOT_GRANTED: u32 = 0xC000_0055;

/// 錠が外れるのを待つスレッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Waiting {
    /// 待っているスレッド。
    thread: ThreadId,
    /// 掛けるハンドル。
    key: FileKey,
    /// 掛ける範囲。
    span: Span,
    /// 掛け方。
    hold: Hold,
}

/// 錠を待つスレッドの列 (並んだ順)。
#[derive(Debug, Default)]
pub(in crate::win) struct LockWaits(VecDeque<Waiting>);

impl LockWaits {
    /// 今掛けられる錠を並んだ順に掛け、掛けたものを列から外して返す。
    ///
    /// # 契約
    /// - 後: 並んだ順に、前に掛けたものも踏まえて掛けられる錠を全て `files` に掛け、列から外して返す。他は列に残る @test(freed_locks_go_to_the_waiting_in_line)
    /// - 変える: files, self.0
    fn grant(&mut self, files: &mut Files) -> Vec<Waiting> {
        let mut granted = Vec::new();
        self.0.retain(|waiting| {
            let got = files.lock(waiting.key, waiting.span, waiting.hold);
            if got {
                granted.push(*waiting);
            }
            !got
        });
        granted
    }

    /// 終わったスレッドの待ちを列から外し、使っていたファイルを返す。
    ///
    /// # 契約
    /// - 拒む: 待っていなければ `None`
    /// - 後: `thread` の待ちを列から外し、掛けようとしたハンドルを返す @test(an_ended_thread_leaves_the_lock_line)
    /// - 変える: self.0
    pub(in crate::win) fn forget(&mut self, thread: ThreadId) -> Option<FileKey> {
        let at = self.0.iter().position(|waiting| waiting.thread == thread)?;
        self.0.remove(at).map(|waiting| waiting.key)
    }

    /// `key` のハンドルで待っているスレッドがいるか。
    ///
    /// # 契約
    /// - 後: `key` のハンドルの待ちが列にあるか @test(an_ended_thread_leaves_the_lock_line)
    pub(in crate::win) fn waits_on(&self, key: FileKey) -> bool {
        self.0.iter().any(|waiting| waiting.key == key)
    }
}

/// 旗 `flags` の掛け方と、待たずに失敗するか (他のビットは見ない)。
///
/// # 契約
/// - 後: 排他の旗があれば排他、無ければ共有。待たない旗があれば真 @kani(lock_flags_choose_the_hold) @test(sake::guests filelockex::the_default_host_matches_windows)
///
/// 篩型で絞らない: ビットの検査は Flux で追えない (docs/flux.md)
#[flux_rs::spec(fn(u32) -> (Hold, bool))]
const fn asked(flags: u32) -> (Hold, bool) {
    let hold = if flags & LOCKFILE_EXCLUSIVE_LOCK != 0 { Hold::Exclusive } else { Hold::Shared };
    (hold, flags & LOCKFILE_FAIL_IMMEDIATELY != 0)
}

/// `lpOverlapped` の指す OVERLAPPED。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Area {
    /// 置き場 (先頭は Internal と InternalHigh)。
    base: Va,
    /// 位置の下と上の 32 ビット。
    offset: [u32; 2],
    /// 済めばシグナルになるイベントのハンドル (0 は無し)。
    event: u32,
}

/// OVERLAPPED を読む。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の返事
/// - 後: 位置とイベント @test(sake::guests overlap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 触れられない理由を覚える
///
/// 篩型で絞らない: 番地はゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Result<Area, Reply>, End>)]
fn area(ctx: &mut Ctx<'_, '_, Kernel32>, at: u32) -> Result<Result<Area, Reply>, End> {
    let base = Va::new(at);
    let read = ctx.read_or_raise::<[u32; 5]>(base)?;
    Ok(read.map(|[_, _, low, high, event]| Area { base, offset: [low, high], event }))
}

/// OVERLAPPED の Internal と InternalHigh に結果を書く (錠の転送量は 0)。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の返事
/// - 後: Internal が `status`、InternalHigh が 0 @test(sake::guests overlap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 触れられない理由を覚える
///
/// 篩型で絞らない: 番地と値はどれでも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32) -> Result<Result<(), Reply>, End>)]
fn report(ctx: &mut Ctx<'_, '_, Kernel32>, base: Va, status: u32) -> Result<Result<(), Reply>, End> {
    let mut words = [0; 8];
    if let Some(internal) = words.first_chunk_mut::<4>() {
        *internal = status.to_le_bytes();
    }
    ctx.write_or_raise(base, &words)
}

/// OVERLAPPED のイベントのハンドルが指すイベント。
///
/// # 契約
/// - 拒む: レジストリのキーのハンドルは止める
/// - 後: 0 なら `Some(None)`、イベントならその合図、他のハンドルは `None` (ERROR_INVALID_HANDLE) @test(sake::guests overlap::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32) -> Result<Option<Option<ObjectId>>, End>)]
fn event_of(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Option<Option<ObjectId>>, End> {
    if handle == 0 {
        return Ok(Some(None));
    }
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Event(event)) => Ok(Some(Some(event))),
        Some(Object::Key(_)) => Err(unsupported(api, Kernel32Case::RegistryKeyHandle)),
        Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::File(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_)) | None => Ok(None),
    }
}

/// `LockFileEx(hFile, dwFlags, dwReserved, nNumberOfBytesToLockLow, nNumberOfBytesToLockHigh, lpOverlapped)`。
///
/// # 契約
/// - 拒む: [`file_of`] と [`event_of`] の拒むもの、または待ちを始められなければ `End`
/// - 後: 掛けられれば Internal を 0 にしてイベントをシグナルにし、最後のエラーを変えずに TRUE。ぶつかれば、待たない旗があれば Internal を STATUS_LOCK_NOT_GRANTED にして ERROR_LOCK_VIOLATION で FALSE、無ければ Internal を STATUS_PENDING にして錠が外れるまで待つ。`dwReserved` が 0 でなければ ERROR_INVALID_PARAMETER、ファイルかイベントでないハンドルは ERROR_INVALID_HANDLE、64 ビットをあふれる範囲は ERROR_INVALID_LOCK_RANGE @test(sake::guests filelockex::the_default_host_matches_windows) @test(sake::guests overlap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 錠を掛けるか列に加えた後で止まる
/// - 順序: 予約の語 → OVERLAPPED → ハンドル → 範囲 → 錠
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn lock_file_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, flags, reserved, len, len_high, overlapped): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "LockFileEx";
    if reserved != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let area = match area(ctx, overlapped)? {
        Ok(area) => area,
        Err(reply) => return Ok(reply),
    };
    if let Err(reply) = report(ctx, area.base, STATUS_PENDING)? {
        return Ok(reply);
    }
    let Some(key) = file_of(ctx, API, handle)? else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    let Some(event) = event_of(ctx, API, area.event)? else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    let [low, high] = area.offset;
    let (start, len) = wide([low, high, len, len_high]);
    let Some(span) = Span::new(start, len) else { return ctx.fail(WinError::INVALID_LOCK_RANGE, FALSE) };
    let (hold, at_once) = asked(flags);
    if ctx.parts().1.files.lock(key, span, hold) {
        return finished(ctx, area.base, event);
    }
    if at_once {
        if let Err(reply) = report(ctx, area.base, STATUS_LOCK_NOT_GRANTED)? {
            return Ok(reply);
        }
        return ctx.fail(WinError::LOCK_VIOLATION, FALSE);
    }
    let (process, thread) = (ctx.process(), ctx.thread());
    if let Some(event) = event {
        // 待つ間にハンドルが閉じられても、済んだときに同じイベントをシグナルにする。
        ctx.env().kernel.signal(process, event, SignalOp::Set(0))?;
        ctx.env().kernel.retain_object(process, event)?;
    }
    let signal = signal_of(ctx, thread)?;
    ctx.parts().1.files.begin(key);
    ctx.dll_mut().lock_waits.0.push_back(Waiting { thread, key, span, hold });
    match or_limit(ctx.env().kernel.wait(thread, &[signal], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::FileLock { area: area.base, event })),
        Ok(WaitStart::Done(_)) => Err(state("錠を待つ合図が待つ前に届いている")),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// 錠が掛かった: 結果を書き、イベントをシグナルにする。
///
/// # 契約
/// - 拒む: イベントに合図を送れなければ `End`
/// - 後: Internal と InternalHigh を 0、イベントをシグナルにして TRUE (最後のエラーは変えない)。書けなければ access violation @test(sake::guests overlap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 結果を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, Option<ObjectId>) -> Result<Reply, End>)]
fn finished(ctx: &mut Ctx<'_, '_, Kernel32>, base: Va, event: Option<ObjectId>) -> Result<Reply, End> {
    if let Err(reply) = report(ctx, base, STATUS_SUCCESS)? {
        return Ok(reply);
    }
    if let Some(event) = event {
        let process = ctx.process();
        ctx.env().kernel.signal(process, event, SignalOp::Set(1))?;
    }
    Ok(Reply::Return(TRUE))
}

/// 錠の待ちが解けた (錠は [`freed`] が掛けてある)。
///
/// # 契約
/// - 拒む: 合図の他で解ければ内部の不変条件の違反
/// - 後: [`finished`] の答えを返し、待つ間保持したイベントを放す @test(sake::guests overlap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 結果を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, Option<ObjectId>, WaitOutcome) -> Result<Reply, End>)]
pub(in crate::win) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, base: Va, event: Option<ObjectId>, outcome: WaitOutcome) -> Result<Reply, End> {
    if !matches!(outcome, WaitOutcome::Signaled { .. }) {
        return Err(state("錠の待ちが合図の他で解けた"));
    }
    let reply = finished(ctx, base, event)?;
    if let Some(event) = event {
        let process = ctx.process();
        ctx.env().kernel.release_object(process, event)?;
    }
    Ok(reply)
}

/// 錠が外れた (UnlockFile・UnlockFileEx・ハンドルを閉じた・スレッドが終わった): 待っている錠のうち掛けられるものを掛けて、そのスレッドを起こす。
///
/// # 契約
/// - 拒む: 待つスレッドの合図が無いか送れなければ `End`
/// - 後: 掛けられた錠のファイルの要求を終え、並んだ順にスレッドを起こす @test(sake::guests overlap::the_default_host_matches_windows)
/// - 変える: core, dll, env
/// - 失敗: 変えうる core, dll, env — 錠を掛けた後で起こす途中で止まる
#[flux_rs::spec(fn(&mut Kernel32, &mut Core, &mut Env) -> Result<(), End>)]
pub(in crate::win) fn freed(dll: &mut Kernel32, core: &mut Core, env: &mut Env<'_>) -> Result<(), End> {
    for granted in dll.lock_waits.grant(&mut core.files) {
        core.files.end(granted.key, 0, false, env.host);
        dll.parking.wake(env, core.process, granted.thread)?;
    }
    Ok(())
}

/// `UnlockFileEx(hFile, dwReserved, nNumberOfBytesToUnlockLow, nNumberOfBytesToUnlockHigh, lpOverlapped)`。
///
/// # 契約
/// - 拒む: [`file_of`] の拒むもの、または待つスレッドを起こせなければ `End`
/// - 後: 同じハンドルで掛けたちょうど同じ範囲の錠を (排他のものから) 一つ外し、掛けられるようになった待ちを掛けて、最後のエラーを変えずに TRUE。`dwReserved` が 0 でなければ ERROR_INVALID_PARAMETER、ファイルでないハンドルは ERROR_INVALID_HANDLE、64 ビットをあふれる範囲は ERROR_INVALID_LOCK_RANGE、錠が無ければ ERROR_NOT_LOCKED で FALSE @test(sake::guests filelockex::the_default_host_matches_windows) @test(sake::guests overlap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 錠を外した後で止まる
/// - 順序: 予約の語 → OVERLAPPED → ハンドル → 範囲 → 錠
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn unlock_file_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, reserved, len, len_high, overlapped): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    if reserved != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    match area(ctx, overlapped)? {
        Ok(Area { base: _, offset: [low, high], event: _ }) => unlock(ctx, "UnlockFileEx", handle, [low, high, len, len_high]),
        Err(reply) => Ok(reply),
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

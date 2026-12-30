//! 共有と排他の、待つこともできる範囲の錠 (kernel32 の LockFileEx・UnlockFileEx)。
//!
//! 範囲の始まりは OVERLAPPED の位置で、結果は OVERLAPPED の Internal (NTSTATUS) にも書く。イベントでないハンドルは、無いのと同じに扱う
//! (読み書きは ERROR_INVALID_HANDLE で断る)。UnlockFileEx はイベントを使わない。LOCKFILE_FAIL_IMMEDIATELY が無ければ、
//! ぶつかる錠が外れるまでスレッドが待つ。待っている錠は、どの錠が外れたときも並んだ順に確かめ、掛けられるものを全て掛ける
//! (Windows 実機 guest/overlap.golden と guest/overlapedge.golden)。

#[cfg(kani)]
mod proofs;

use sake::win::portable::OverlappedAt;
use kome::{WaitOutcome, Deadline, Interruptible, SignalOp, WaitMode, WaitStart};
use sake::end::{End, or_limit};
use sake::win::ctx::Ctx;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::kernel32::notice::Notice;
use crate::notice::finished;
use sake_kernel32_core::notice::Area;
use sake::win::kernel32::overlapped::Status;
use sake::win::env::Env;
use sake::win::{Core, Reply, state, Pending};
use sake::win::args::{DataLength, Flags, Reserved};
use sake::win::handles::Handle;
use sake::svc::files::{Hold, Span};
use sake::win::api::{Api, FALSE, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::error::WinError;
use crate::lock::{Lockable, lockable, wide};
use crate::overlapped::event_of;
use sake::win::kernel32::ports::signal_of;
use sake::win::kernel32::lockex::Waiting;

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "LockFileEx", portable lock_file_ex),
    api!(Kernel32, "UnlockFileEx", portable unlock_file_ex),
];

/// 掛けられなければ待たずに失敗する。
const LOCKFILE_FAIL_IMMEDIATELY: u32 = 1;

/// 排他の錠。
const LOCKFILE_EXCLUSIVE_LOCK: u32 = 2;

/// 旗 `flags` の掛け方と、待たずに失敗するか (他のビットは見ない)。
///
/// # 契約
/// - 後: 排他の旗があれば排他、無ければ共有。待たない旗があれば真 @kani(lock_flags_choose_the_hold) @test(sake::guests overlap::the_default_host_matches_windows)
const fn asked(flags: u32) -> (Hold, bool) {
    let hold = if flags & LOCKFILE_EXCLUSIVE_LOCK != 0 { Hold::Exclusive } else { Hold::Shared };
    (hold, flags & LOCKFILE_FAIL_IMMEDIATELY != 0)
}

/// LockFileEx と UnlockFileEx の相手。
///
/// # 契約
/// - 拒む: [`lockable`] の拒むもの、FILE_FLAG_OVERLAPPED で開いたファイル (錠の知らせ方を Windows で測っていない)
/// - 後: [`lockable`] の答え @test(sake::guests overlap::the_default_host_matches_windows)
fn target(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Lockable, End> {
    let target = lockable(ctx, api, handle)?;
    match target {
        Lockable::File(key) if needs::async_files(ctx).contains_key(&key) => Err(unsupported(api, Kernel32Case::AsyncLock)),
        Lockable::File(_) | Lockable::Null | Lockable::Refused(_) => Ok(target),
    }
}

/// `LockFileEx(hFile, dwFlags, dwReserved, nNumberOfBytesToLockLow, nNumberOfBytesToLockHigh, lpOverlapped)`。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの、または待ちを始められなければ `End`
/// - 後: 掛けられれば Internal を 0 にしてイベントをシグナルにし、最後のエラーを変えずに TRUE (NUL は何も掛けずに同じ)。ぶつかれば、待たない旗があれば Internal を STATUS_LOCK_NOT_GRANTED にして ERROR_LOCK_VIOLATION で FALSE、無ければ Internal を STATUS_PENDING にして錠が外れるまで待つ。64 ビットをあふれる範囲は Internal を STATUS_INVALID_LOCK_RANGE にして ERROR_INVALID_LOCK_RANGE。`dwReserved` が 0 でなければ ERROR_INVALID_PARAMETER、パイプは ERROR_INVALID_FUNCTION、ファイルでないハンドルは ERROR_INVALID_HANDLE。イベントでないハンドルは、イベントが無いのと同じ @test(sake::guests overlap::the_default_host_matches_windows) @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 錠を掛けるか列に加えた後で止まる
/// - 順序: 予約の語 → OVERLAPPED → ハンドル → 範囲 → 錠
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Flags, Reserved, DataLength, DataLength, OverlappedAt)) -> Result<Reply, End>)]
fn lock_file_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, flags, reserved, len, len_high, overlapped): (Handle, Flags, Reserved, DataLength, DataLength, OverlappedAt)) -> Result<Reply, End> {
    let overlapped = overlapped.at();
    const API: &str = "LockFileEx";
    if reserved.0 != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let area = match crate::notice::begun(ctx, overlapped.get())? {
        Ok(area) => area,
        Err(reply) => return Ok(reply),
    };
    let target = target(ctx, API, handle.0)?;
    if let Lockable::Refused(error) = target {
        return ctx.fail(error, FALSE);
    }
    let notice = Notice { base: area.base, event: event_of(ctx, area.event).ok().flatten(), silent: false };
    let Lockable::File(key) = target else { return finished(ctx, Some(notice), Status::Success, 0) };
    let [low, high] = area.offset;
    let (start, len) = wide([low, high, len.0, len_high.0]);
    let Some(span) = Span::new(sake_geom::Span { start, len }) else { return finished(ctx, Some(notice), Status::InvalidLockRange, 0) };
    let (hold, at_once) = asked(flags.0);
    if ctx.parts().1.files.lock(key, span, hold) {
        return finished(ctx, Some(notice), Status::Success, 0);
    }
    if at_once {
        return finished(ctx, Some(notice), Status::LockNotGranted, 0);
    }
    let (process, thread) = (ctx.process(), ctx.thread());
    if let Some(event) = notice.event {
        ctx.env().kernel.signal(process, event, SignalOp::Set(0))?;
    }
    crate::notice::kept(ctx, notice)?;
    let signal = signal_of(ctx, thread)?;
    ctx.parts().1.files.begin(key);
    ctx.dll_mut().lock_waits.line_up(Waiting { thread, key, span, hold });
    match or_limit(ctx.env().kernel.wait(thread, &[signal], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::FileLock { notice })),
        Ok(WaitStart::Done(_)) => Err(state("錠を待つ合図が待つ前に届いている")),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// `UnlockFileEx(hFile, dwReserved, nNumberOfBytesToUnlockLow, nNumberOfBytesToUnlockHigh, lpOverlapped)`。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの、または待つスレッドを起こせなければ `End`
/// - 後: 同じハンドルで掛けたちょうど同じ範囲の錠を (排他のものから) 一つ外し、掛けられるようになった待ちを掛け、Internal を 0 にして、最後のエラーを変えずに TRUE (NUL は何も外さずに同じ)。64 ビットをあふれる範囲は ERROR_INVALID_LOCK_RANGE、錠が無ければ ERROR_NOT_LOCKED で FALSE、Internal はその NTSTATUS。`dwReserved` が 0 でなければ ERROR_INVALID_PARAMETER、パイプは ERROR_INVALID_FUNCTION、ファイルでないハンドルは ERROR_INVALID_HANDLE で FALSE、Internal は変えない @test(sake::guests overlap::the_default_host_matches_windows) @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 錠を外した後で止まる
/// - 順序: 予約の語 → OVERLAPPED → ハンドル → 範囲 → 錠
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Reserved, DataLength, DataLength, OverlappedAt)) -> Result<Reply, End>)]
fn unlock_file_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, reserved, len, len_high, overlapped): (Handle, Reserved, DataLength, DataLength, OverlappedAt)) -> Result<Reply, End> {
    let overlapped = overlapped.at();
    if reserved.0 != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let Area { base, offset: [low, high], event: _ } = match crate::notice::area(ctx, overlapped.get())? {
        Ok(area) => area,
        Err(reply) => return Ok(reply),
    };
    let status = match target(ctx, "UnlockFileEx", handle.0)? {
        Lockable::Refused(error) => return ctx.fail(error, FALSE),
        Lockable::Null => Status::Success,
        Lockable::File(key) => {
            let (start, len) = wide([low, high, len.0, len_high.0]);
            match Span::new(sake_geom::Span { start, len }) {
                None => Status::InvalidLockRange,
                Some(span) if ctx.parts().1.files.unlock(key, span) => Status::Success,
                Some(_) => Status::RangeNotLocked,
            }
        }
    };
    let (dll, core, env) = ctx.parts();
    freed(dll, core, env)?;
    // イベントは使わない (guest/overlapedge.golden の unlock.unset)。
    finished(ctx, Some(Notice { base, event: None, silent: false }), status, 0)
}

/// 錠の待ちが解けた (錠は [`freed`] が掛けてある)。
///
/// # 契約
/// - 拒む: 合図の他で解ければ内部の不変条件の違反
/// - 後: [`finished`] の答えを返し、待つ間保持したイベントを放す @test(sake::guests overlap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 結果を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Notice, WaitOutcome) -> Result<Reply, End>)]
pub(crate) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, notice: Notice, outcome: WaitOutcome) -> Result<Reply, End> {
    if !matches!(outcome, WaitOutcome::Signaled { .. }) {
        return Err(state("錠の待ちが合図の他で解けた"));
    }
    let reply = finished(ctx, Some(notice), Status::Success, 0)?;
    crate::notice::left(ctx, notice)?;
    Ok(reply)
}

/// 錠が外れた (UnlockFile・UnlockFileEx・ハンドルを閉じた・スレッドが終わった): 待っている錠のうち掛けられるものを掛けて、そのスレッドを起こす。
///
/// # 契約
/// - 拒む: 待つスレッドの合図が無いか送れなければ `End`
/// - 後: 掛けられた錠のファイルの要求を終え、並んだ順にスレッドを起こす @test(sake::guests overlap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Kernel32, &mut Core, &mut Env) -> Result<(), End>)]
pub fn freed(dll: &mut Kernel32, core: &mut Core, env: &mut Env<'_>) -> Result<(), End> {
    for granted in dll.lock_waits.grant(&mut core.files) {
        core.files.end(granted.key, 0, None, env.host);
        sake::win::kernel32::park::wake(&dll.parking, env, (core.process, granted.thread))?;
    }
    Ok(())
}

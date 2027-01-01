//! ファイルの範囲の錠と書き出し (kernel32 の LockFile・UnlockFile・LockFileEx・UnlockFileEx・FlushFileBuffers)。
//!
//! 錠は掛けたハンドルのもので、閉じるまで残る。同じファイルを開いた他のハンドルの読み書きは、錠とぶつかれば
//! ERROR_LOCK_VIOLATION で拒む。ファイルの終わりより後ろにも掛けられる (Windows 実機 guest/filelock.golden)。
//! LockFileEx の範囲の始まりは OVERLAPPED の位置で、結果は OVERLAPPED の Internal (NTSTATUS) にも書く。イベントで
//! ないハンドルは、無いのと同じに扱う。UnlockFileEx はイベントを使わない。LOCKFILE_FAIL_IMMEDIATELY が無ければ、
//! ぶつかる錠が外れるまでスレッドが待つ。待っている錠は、どの錠が外れたときも並んだ順に確かめ、掛けられるものを
//! 全て掛ける (Windows 実機 guest/overlap.golden と guest/overlapedge.golden)。

pub mod flush;
#[cfg(kani)]
mod proofs;
mod waits;

#[cfg(test)]
pub(crate) mod tests;

use kome::{Deadline, ObjectId, ThreadId, WaitMode};
use sake_core::end::Broken;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::counts::Halves32;
use sake_kernel32_core::error::WinError;
use sake_kernel32_core::handles::{FileKey, Object};
use sake_kernel32_core::notice::{self, Sheet};
use sake_kernel32_core::pipe::table::types::Notice;
use sake_kernel32_core::status::Status;
use sake_kernel32_core::sync::EndKey;
use sake_kernel32_core::word::{FALSE, TRUE};
use sake_save::Save;
use sake_winapi::args::{DataLength, Flags, Handle, Number, Reserved};
use sake_winapi::portable::OverlappedAt;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::wait::{Signals, Wait, Woken};

pub use waits::{LockWaits, Waiting};

use crate::files::{Files, Hold, Span};

/// 掛けられなければ待たずに失敗する。
const LOCKFILE_FAIL_IMMEDIATELY: u32 = 1;

/// 排他の錠。
const LOCKFILE_EXCLUSIVE_LOCK: u32 = 2;

const CURRENT_PROCESS: u32 = 0xFFFF_FFFF;
const CURRENT_THREAD: u32 = 0xFFFF_FFFE;

/// 錠の関数の触る状態。
pub trait Locking: Sheet {
    /// 開いているファイル。
    fn files(&mut self) -> &mut Files;

    /// 錠を待つスレッドの列。
    fn lock_waits(&mut self) -> &mut LockWaits;

    /// パイプの端が、同期の読み書きの最中か。
    fn pipe_busy(&self, end: EndKey) -> bool;

    /// ファイルが FILE_FLAG_OVERLAPPED で開いたものか。
    fn overlapped_file(&self, key: FileKey) -> bool;

    /// 呼んだスレッド。
    fn locker(&self) -> ThreadId;

    /// 呼んだスレッドの起こす合図 (無ければ作る)。
    ///
    /// # Errors
    ///
    /// 作れなければ [`Halt`]。
    fn lock_signal(&mut self) -> Result<ObjectId, Halt>;

    /// 並んで待つ `thread` を起こす。
    ///
    /// # Errors
    ///
    /// 合図を送れなければ [`Halt`]。
    fn wake(&mut self, thread: ThreadId) -> Result<(), Halt>;

    /// `key` のファイルの要求を一つ終える。
    fn request_done(&mut self, key: FileKey);
}

/// 錠と書き出しの相手になるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lockable {
    /// 開いているファイル。
    File(FileKey),
    /// NUL の装置 (錠はいつも成功し、何も残らない)。
    Null,
    /// 錠を掛けられないもの。
    Refused(WinError),
}

/// ハンドル `handle` の指す、錠の相手。現在のプロセスの疑似ハンドル、無いハンドル、ファイルでないカーネルのオブジェクトは
/// ERROR_INVALID_HANDLE、パイプは ERROR_INVALID_FUNCTION。
fn lockable<S: Locking + ?Sized>(state: &mut S, handle: u32) -> Result<Lockable, Halt> {
    if handle == CURRENT_PROCESS {
        return Ok(Lockable::Refused(WinError::INVALID_HANDLE));
    }
    if handle == CURRENT_THREAD {
        return Err(Halt::Refused(Kernel32Case::PseudoHandle.into()));
    }
    let (busy, target) = match state.object(handle) {
        Some(Object::File(key)) => {
            let file = state.files().get(key).ok_or(Halt::Broken(Broken::State("ハンドルの指すファイルが無い")))?;
            (file.busy(), Lockable::File(key))
        }
        Some(Object::Null) => (false, Lockable::Null),
        Some(Object::Pipe(end)) => (state.pipe_busy(end), Lockable::Refused(WinError::INVALID_FUNCTION)),
        Some(Object::ConsoleOutput(_)) => return Err(Halt::Refused(Kernel32Case::LockConsole.into())),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => return Err(Halt::Refused(Kernel32Case::RegistryKeyHandle.into())),
        Some(Object::Socket(_)) => return Err(Halt::Refused(Kernel32Case::SocketHandle.into())),
        Some(Object::Directory(_)) => return Err(Halt::Refused(Kernel32Case::DirectoryHandle.into())),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_) | Object::Shared(_)) | None => (false, Lockable::Refused(WinError::INVALID_HANDLE)),
    };
    if busy { Err(Halt::Refused(Kernel32Case::ConcurrentSyncReadWrite.into())) } else { Ok(target) }
}

/// 位置と長さの上下の 32 ビットずつの語 (下、上、下、上) を 64 ビットの組にする。
fn wide([low, high, len, len_high]: [u32; 4]) -> (u64, u64) {
    (Halves32 { low, high }.quad(), Halves32 { low: len, high: len_high }.quad())
}

/// 語 `words` の指す範囲。64 ビットをあふれれば無し。
fn span_of(words: [u32; 4]) -> Option<Span> {
    let (start, len) = wide(words);
    Span::new(sake_geom::Span { start, len })
}

/// 旗 `flags` の掛け方と、待たずに失敗するか (他のビットは見ない)。
const fn asked(flags: u32) -> (Hold, bool) {
    let hold = if flags & LOCKFILE_EXCLUSIVE_LOCK != 0 { Hold::Exclusive } else { Hold::Shared };
    (hold, flags & LOCKFILE_FAIL_IMMEDIATELY != 0)
}

/// 錠が外れた (UnlockFile・UnlockFileEx・ハンドルを閉じた): 待っている錠のうち掛けられるものを掛けて、そのスレッドを起こす。
///
/// # Errors
///
/// 待つスレッドを起こせなければ [`Halt`]。
///
/// # 契約
/// - 後: 掛けられた錠のファイルの要求を終え、並んだ順にスレッドを起こす @test(unlocking_wakes_the_waiting)
pub fn freed<S: Locking + ?Sized>(state: &mut S) -> Result<(), Halt> {
    let mut waits = core::mem::take(state.lock_waits());
    let granted = waits.grant(state.files());
    *state.lock_waits() = waits;
    for granted in granted {
        state.request_done(granted.key);
        state.wake(granted.thread)?;
    }
    Ok(())
}

/// `LockFile` の引数: ハンドル、位置の下と上、長さの下と上。
pub type RangeArgs = (Handle, Number, Number, DataLength, DataLength);

/// 錠を `change` で変える。変えられなければ `refused` で FALSE。
fn change_lock(state: &mut dyn Locking, (handle, low, high, len, len_high): RangeArgs, change: fn(&mut Files, FileKey, Span) -> bool, refused: WinError) -> Result<Answer, Halt> {
    let key = match lockable(state, handle.0)? {
        Lockable::File(key) => key,
        Lockable::Null => return Ok(Answer::new(TRUE)),
        Lockable::Refused(error) => return Ok(Answer::fail(error, FALSE)),
    };
    let Some(span) = span_of([low.0, high.0, len.0, len_high.0]) else { return Ok(Answer::fail(WinError::INVALID_LOCK_RANGE, FALSE)) };
    Ok(if change(state.files(), key, span) { Answer::new(TRUE) } else { Answer::fail(refused, FALSE) })
}

/// `LockFile(hFile, 位置の下, 上, 長さの下, 上)`: 排他の錠を掛ける。ぶつかれば ERROR_LOCK_VIOLATION で FALSE。
///
/// # Errors
///
/// 扱わないハンドル。
///
/// # 契約
/// - 後: 掛けられれば最後のエラーを変えずに TRUE @test(a_lock_is_taken_and_released_by_its_range)
pub fn lock_file(state: &mut dyn Locking, args: RangeArgs) -> Result<Answer, Halt> {
    change_lock(state, args, |files, key, span| files.lock(key, span, Hold::Exclusive), WinError::LOCK_VIOLATION)
}

/// `UnlockFile(hFile, 位置の下, 上, 長さの下, 上)`: 同じハンドルで掛けたちょうど同じ範囲の錠を外し、待っていた錠を掛ける。
///
/// # Errors
///
/// 扱わないハンドルか、待つスレッドを起こせない。
///
/// # 契約
/// - 後: 外せれば TRUE、無ければ ERROR_NOT_LOCKED で FALSE @test(a_lock_is_taken_and_released_by_its_range)
pub fn unlock_file(state: &mut dyn Locking, args: RangeArgs) -> Result<Answer, Halt> {
    let answer = change_lock(state, args, Files::unlock, WinError::NOT_LOCKED)?;
    freed(state)?;
    Ok(answer)
}

/// LockFileEx と UnlockFileEx の相手。
fn target<S: Locking + ?Sized>(state: &mut S, handle: u32) -> Result<Lockable, Halt> {
    let target = lockable(state, handle)?;
    match target {
        Lockable::File(key) if state.overlapped_file(key) => Err(Halt::Refused(Kernel32Case::AsyncLock.into())),
        Lockable::File(_) | Lockable::Null | Lockable::Refused(_) => Ok(target),
    }
}

/// LockFileEx の待ちの続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Locked {
    /// OVERLAPPED の結果を書く所 (イベントは待つ間保持する)。
    notice: Notice,
}

/// `LockFileEx(hFile, dwFlags, dwReserved, 長さの下, 上, lpOverlapped)`。
///
/// 掛けられれば Internal を 0 にしてイベントを
/// シグナルにし、最後のエラーを変えずに TRUE。ぶつかれば、待たない旗があれば Internal を STATUS_LOCK_NOT_GRANTED に
/// して ERROR_LOCK_VIOLATION で FALSE、無ければ Internal を STATUS_PENDING にして錠が外れるまで待つ。
pub struct LockFileEx;

impl Operation for LockFileEx {
    type Args = (Handle, Flags, Reserved, DataLength, DataLength, OverlappedAt);
    type State<'a> = &'a mut dyn Locking;
    type Ask = Wait;
    type Next = Locked;

    fn start(state: Self::State<'_>, (handle, flags, reserved, len, len_high, overlapped): Self::Args) -> Result<Step<Wait, Locked>, Halt> {
        if reserved.0 != 0 {
            return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, FALSE)));
        }
        let area = notice::begun(state, overlapped.at().get())?;
        let target = target(state, handle.0)?;
        if let Lockable::Refused(error) = target {
            return Ok(Step::Done(Answer::fail(error, FALSE)));
        }
        let notice = Notice { base: area.base, event: notice::event_of(state, area.event).ok().flatten(), silent: false };
        let finished = |state: &mut dyn Locking, status| notice::finished(state, Some(notice), status, 0).map(Step::Done);
        let Lockable::File(key) = target else { return finished(state, Status::Success) };
        let [low, high] = area.offset;
        let Some(span) = span_of([low, high, len.0, len_high.0]) else { return finished(state, Status::InvalidLockRange) };
        let (hold, at_once) = asked(flags.0);
        if state.files().lock(key, span, hold) {
            return finished(state, Status::Success);
        }
        if at_once {
            return finished(state, Status::LockNotGranted);
        }
        if let Some(event) = notice.event {
            state.signal(event, 0)?;
        }
        notice::kept(state, notice)?;
        let signal = state.lock_signal()?;
        let thread = state.locker();
        state.files().begin(key);
        state.lock_waits().line_up(Waiting { thread, key, span, hold }, notice.event);
        let wait = Wait { signals: Signals::One(signal), mode: WaitMode::Any, deadline: Deadline::Never, alertable: false };
        Ok(Step::Ask(wait, Locked { notice }))
    }

    fn resume(state: Self::State<'_>, Locked { notice }: Locked, woken: Woken) -> Result<Step<Wait, Locked>, Halt> {
        match woken {
            Woken::Signaled(_) => {}
            Woken::Refused => return Err(Halt::Exhausted(kome::Resource::Objects)),
            Woken::All | Woken::TimedOut | Woken::Alerted => return Err(Halt::Broken(Broken::State("錠の待ちが合図の他で解けた"))),
        }
        let thread = state.locker();
        state.lock_waits().woke(thread);
        let answer = notice::finished(state, Some(notice), Status::Success, 0)?;
        notice::left(state, notice)?;
        Ok(Step::Done(answer))
    }
}

/// `UnlockFileEx(hFile, dwReserved, 長さの下, 上, lpOverlapped)`: 錠を一つ外して待っていた錠を掛け、Internal に結果を書く。
///
/// # Errors
///
/// 触れられない OVERLAPPED、扱わないハンドル、待つスレッドを起こせない。
///
/// # 契約
/// - 後: 外せれば Internal を 0 にして TRUE。予約の語が 0 でなければ ERROR_INVALID_PARAMETER @test(unlocking_wakes_the_waiting)
pub fn unlock_file_ex(state: &mut dyn Locking, (handle, reserved, len, len_high, overlapped): (Handle, Reserved, DataLength, DataLength, OverlappedAt)) -> Result<Answer, Halt> {
    if reserved.0 != 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let area = notice::area(state, overlapped.at().get())?;
    let [low, high] = area.offset;
    let status = match target(state, handle.0)? {
        Lockable::Refused(error) => return Ok(Answer::fail(error, FALSE)),
        Lockable::Null => Status::Success,
        Lockable::File(key) => match span_of([low, high, len.0, len_high.0]) {
            None => Status::InvalidLockRange,
            Some(span) if state.files().unlock(key, span) => Status::Success,
            Some(_) => Status::RangeNotLocked,
        },
    };
    freed(state)?;
    // イベントは使わない (guest/overlapedge.golden の unlock.unset)。
    notice::finished(state, Some(Notice { base: area.base, event: None, silent: false }), status, 0)
}

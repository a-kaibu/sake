//! ハンドルの指すイベントとセマフォを合図する関数 (`SetEvent`・`ResetEvent`・`PulseEvent`・`ReleaseSemaphore`)。
//!
//! セマフォの残りの数は kome の合図の数 (待ちが成立するたびに 1 減る、上限は最大の数) にする。SDL 1.2 の waveOut の音は、
//! 出し終えた区画ごとに `ReleaseSemaphore` し、音のスレッドがそれを待つ (guest/semaphore.golden)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::{Kernel, ProcessId, Refusal, SignalOp};
use sake_num::Clamped as _;
use sake_winapi::args::{Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Memory, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::handles::{Handles, Object};

const TRUE: u32 = 1;
const FALSE: u32 = 0;
const CURRENT_PROCESS: Handle = Handle(0xFFFF_FFFF);
const CURRENT_THREAD: Handle = Handle(0xFFFF_FFFE);

/// ゲストのメモリと、kome の合図の口。
pub trait Signals: Memory {
    /// kome。合図はこれで変える。
    fn kernel(&mut self) -> &mut Kernel;
}

/// 合図する関数の借りる状態。
pub struct Signaling<'a> {
    /// ハンドルの表。
    pub handles: &'a Handles,
    /// ゲストのメモリと kome。
    pub world: &'a mut dyn Signals,
    /// 呼んだプロセス。
    pub process: ProcessId,
}

/// イベントの印の変え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    /// 立てる (`SetEvent`)。
    Set,
    /// 下ろす (`ResetEvent`)。
    Reset,
    /// 立てて、待っているスレッドを起こしてから下ろす (`PulseEvent`)。
    Pulse,
}

impl Mark {
    /// kome の合図に順に置く数。
    ///
    /// # 契約
    /// - 後: 立てるなら 1、下ろすなら 0、起こすなら 1 の後に 0 @kani(event_mark_counts) @test(sake::guests syncex::the_default_host_matches_windows)
    const fn counts(self) -> &'static [u64] {
        match self {
            Self::Set => &[1],
            Self::Reset => &[0],
            Self::Pulse => &[1, 0],
        }
    }
}

/// 疑似ハンドルは扱わない。
pub(super) fn real(handle: Handle) -> Result<(), Halt> {
    if handle == CURRENT_PROCESS || handle == CURRENT_THREAD { Err(Halt::Refused(Kernel32Case::PseudoHandle.into())) } else { Ok(()) }
}

/// イベント `handle` の印を `how` にする。
///
/// # 契約
/// - 拒む: 疑似ハンドルか、レジストリのキーのハンドル
/// - 後: 状態を変える権利のあるイベントなら印を `how` の数に順に置いて TRUE (最後のエラーは変えない)。権利が無ければ `ERROR_ACCESS_DENIED`、イベントでなければ `ERROR_INVALID_HANDLE` で FALSE @test(events_follow_their_marks)
fn mark(state: Signaling<'_>, handle: Handle, how: Mark) -> Result<Answer, Halt> {
    real(handle)?;
    let event = match state.handles.get(handle) {
        Some(Object::Event(event)) => event,
        Some(Object::Key(..) | Object::Desktop | Object::Station) => return Err(Halt::Refused(Kernel32Case::RegistryKeyHandle.into())),
        Some(Object::Null | Object::Pipe(_) | Object::ConsoleOutput(_) | Object::File(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Change(_) | Object::Port(_) | Object::Shared(_)) | None => return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)),
    };
    if let Err(error) = event.rights.changes() {
        return Ok(Answer::fail(error, FALSE));
    }
    for count in how.counts() {
        state.world.kernel().signal(state.process, event.object, SignalOp::Set(*count))?;
    }
    Ok(Answer::new(TRUE))
}

/// `SetEvent`: イベントの印を立てる。
///
/// # Errors
///
/// 扱わないハンドル。
///
/// # 契約
/// - 後: 上の通り @test(events_follow_their_marks) @test(sake::guests resetevent::the_default_host_matches_windows)
pub fn set_event(state: Signaling<'_>, (handle,): (Handle,)) -> Result<Answer, Halt> {
    mark(state, handle, Mark::Set)
}

/// `ResetEvent`: イベントの印を下ろす。
///
/// # Errors
///
/// 扱わないハンドル。
///
/// # 契約
/// - 後: 上の通り @test(events_follow_their_marks) @test(sake::guests resetevent::the_default_host_matches_windows)
pub fn reset_event(state: Signaling<'_>, (handle,): (Handle,)) -> Result<Answer, Halt> {
    mark(state, handle, Mark::Reset)
}

/// `PulseEvent`: 今待っているスレッドを (手動なら全て、自動なら一つ) 起こし、印を下ろす。
///
/// # Errors
///
/// 扱わないハンドル。
///
/// # 契約
/// - 後: 上の通り @test(events_follow_their_marks) @test(sake::guests syncex::the_default_host_matches_windows)
pub fn pulse_event(state: Signaling<'_>, (handle,): (Handle,)) -> Result<Answer, Halt> {
    mark(state, handle, Mark::Pulse)
}

/// `ReleaseSemaphore(セマフォ, 増やす数, 前の数の書き先)`。
///
/// 正でない数は (ハンドルを調べる前に) `ERROR_INVALID_PARAMETER` (閉じたハンドルでも。guest/kernelrandom.golden)。
///
/// # Errors
///
/// 疑似ハンドル、前の数を書けない (数は増えたまま)、kome の失敗。
///
/// # 契約
/// - 後: 数を `count` 増やし、前の数を書いて (NULL なら書かず) TRUE。最大の数を超えるなら数を変えずに `ERROR_TOO_MANY_POSTS`、状態を変える権利が無ければ `ERROR_ACCESS_DENIED`、セマフォでなければ `ERROR_INVALID_HANDLE` で FALSE @test(releasing_a_semaphore_counts_up) @test(sake::guests semaphore::the_default_host_matches_windows)
/// - 順序: 数を増やしてから前の数を書く
pub fn release_semaphore(state: Signaling<'_>, (handle, count, previous): (Handle, Number, Va)) -> Result<Answer, Halt> {
    if count.0.cast_signed() <= 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    real(handle)?;
    let Some(Object::Semaphore(semaphore)) = state.handles.get(handle) else {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE));
    };
    if let Err(error) = semaphore.rights.changes() {
        return Ok(Answer::fail(error, FALSE));
    }
    let before = match state.world.kernel().signal(state.process, semaphore.object, SignalOp::Add(u64::from(count.0))) {
        Ok(before) => before,
        Err(kome::Error::Refused(Refusal::SignalOverflow)) => return Ok(Answer::fail(WinError::TOO_MANY_POSTS, FALSE)),
        Err(error) => return Err(error.into()),
    };
    if previous.get() != 0 {
        Guest::new(state.world, state.process).write(previous, &u32::clamped(before).to_le_bytes())?;
    }
    Ok(Answer::new(TRUE))
}

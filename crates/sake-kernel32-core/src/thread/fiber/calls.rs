//! ファイバーを作る・消す・確かめる関数。切り替えは [`super::switch`]。

use sake_mem::guest::Va;
use sake_pe::StackSizes;
use sake_winapi::args::{DataLength, Flags};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::{Begin, Fiber, Fibered, Floats, Place, Stack, Standing, TEB_FIBER, guest};
use crate::cases::Kernel32Case;
use crate::exception::thread::{broken, surely};
use crate::memory::regions::At;
use crate::thread::fls::Cleanup;
use crate::thread::stack::{Asked, reservation};
use crate::word::{FALSE, TRUE};

/// FIBER_FLAG_FLOAT_SWITCH: x87 と SSE の制御の値もファイバーごとに持つ。
const FLOAT_SWITCH: u32 = 1;

/// ファイバーの記録としてゲストに渡すブロックの大きさ。ゲストが読み書きしてよいのは先頭の引数だけ。
const RECORD: u32 = 0x40;

/// フラグ `flags` のファイバーが始めに持つ制御の値。決まりの無いビットがあれば INVALID_PARAMETER。
///
/// # 契約
/// - 後: FIBER_FLAG_FLOAT_SWITCH なら始めの値、0 なら `None` @kani(fiber_flags)
pub(super) const fn floats(flags: Flags) -> Result<Option<Floats>, WinError> {
    match flags.0 {
        0 => Ok(None),
        FLOAT_SWITCH => Ok(Some(Floats::FRESH)),
        _ => Err(WinError::INVALID_PARAMETER),
    }
}

/// 頼まれた大きさ `asked` の 0 を、実行ファイルのヘッダ `image` の値にした、スタックの大きさ。
///
/// # 契約
/// - 後: 0 でない大きさはそのまま、0 はヘッダの値 @kani(fiber_stack_sizes)
pub(super) const fn sizes(image: StackSizes, asked: StackSizes) -> StackSizes {
    StackSizes { reserve: if asked.reserve == 0 { image.reserve } else { asked.reserve }, commit: if asked.commit == 0 { image.commit } else { asked.commit } }
}

/// 記録のブロックを取り、先頭に引数 `parameter` を書く。取れなければ `None`。
fn record<S: Fibered>(state: &mut S, parameter: Va) -> Result<Option<u32>, Halt> {
    let Some(record) = state.take(RECORD, true)? else { return Ok(None) };
    surely(guest(state).write_words(Va::new(record), &[parameter.get()]), "ファイバーの記録へ書けない")?;
    Ok(Some(record))
}

/// 記録 `record` のブロックを返す。
fn give<S: Fibered>(state: &mut S, record: u32) -> Result<(), Halt> {
    if state.give(record)? { Ok(()) } else { Err(broken("ファイバーの記録のブロックが無い")) }
}

/// スレッド環境の今のファイバーの欄を `value` にする。
fn show<S: Fibered>(state: &mut S, value: u32) -> Result<(), Halt> {
    let at = state.environment()?.wrapping_add(TEB_FIBER);
    surely(guest(state).write_words(at, &[value]), "スレッド環境へ書けない")
}

/// `ConvertThreadToFiber(lpParameter)`: フラグ 0 の [`convert_thread_to_fiber_ex`] と同じ。
///
/// # Errors
///
/// [`convert_thread_to_fiber_ex`] と同じ。
pub fn convert_thread_to_fiber<S: Fibered>(state: &mut S, (parameter,): (Va,)) -> Result<Answer, Halt> {
    convert_thread_to_fiber_ex(state, (parameter, Flags(0)))
}

/// `ConvertThreadToFiberEx(lpParameter, dwFlags)`: 今のスレッドをファイバーにして、記録の番地を返す。
///
/// # 契約
/// - 後: 今のファイバーは新しい記録。知らないフラグなら INVALID_PARAMETER、もうファイバーなら ALREADY_FIBER (フラグが先)、記録を取れなければ NOT_ENOUGH_MEMORY で 0 @test(any_switches_give_every_fiber_back_its_own_state) @test(refused_calls_change_nothing) @test(sake::guests fiber::the_default_host_matches_windows)
///
/// # Errors
///
/// スレッド環境か記録に触れられない内部の障害。
pub fn convert_thread_to_fiber_ex<S: Fibered>(state: &mut S, (parameter, flags): (Va, Flags)) -> Result<Answer, Halt> {
    let thread = state.thread();
    let floats = match floats(flags) {
        Ok(floats) => floats,
        Err(error) => return Ok(Answer::fail(error, 0)),
    };
    if state.fibers().current(thread).is_some() {
        return Ok(Answer::fail(WinError::ALREADY_FIBER, 0));
    }
    let Some(made) = record(state, parameter)? else { return Ok(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0)) };
    show(state, made)?;
    state.fibers().convert(thread, made, floats);
    Ok(Answer::new(made))
}

/// `ConvertFiberToThread()`: 今のファイバーの記録を放して、普通のスレッドに戻す (スタックと FLS の欄はスレッドに残る)。
///
/// # 契約
/// - 後: 記録は無く TRUE。ファイバーでなければ ALREADY_THREAD で FALSE @test(any_switches_give_every_fiber_back_its_own_state) @test(refused_calls_change_nothing) @test(sake::guests fiber::the_default_host_matches_windows)
///
/// # Errors
///
/// スレッド環境に書けないか、記録のブロックが無い内部の障害。
pub fn convert_fiber_to_thread<S: Fibered>(state: &mut S, (): ()) -> Result<Answer, Halt> {
    let thread = state.thread();
    let Some(record) = state.fibers().revert(thread) else { return Ok(Answer::fail(WinError::ALREADY_THREAD, FALSE)) };
    show(state, 0)?;
    give(state, record)?;
    Ok(Answer::new(TRUE))
}

/// `CreateFiber(dwStackSize, lpStartAddress, lpParameter)`: 確定する大きさだけを頼む [`create_fiber_ex`] と同じ。
///
/// # Errors
///
/// [`create_fiber_ex`] と同じ。
pub fn create_fiber<S: Fibered>(state: &mut S, (commit, start, parameter): (DataLength, Va, Va)) -> Result<Answer, Halt> {
    create_fiber_ex(state, (commit, DataLength(0), Flags(0), start, parameter))
}

/// `CreateFiberEx(dwStackCommitSize, dwStackReserveSize, dwFlags, lpStartAddress, lpParameter)`: スタックを取り、最初の切り替えで
/// `lpStartAddress` から始まるファイバーを作って、記録の番地を返す。
///
/// # 契約
/// - 後: 新しい記録のファイバーは眠っている。知らないフラグなら INVALID_PARAMETER、スタックが入らない大きさなら [`reservation`] のエラー、取れなければ NOT_ENOUGH_MEMORY で 0 @test(any_switches_give_every_fiber_back_its_own_state) @test(refused_calls_change_nothing) @test(sake::guests fiber::the_default_host_matches_windows)
///
/// # Errors
///
/// 記録に書けないか、カーネルの内部の障害。
pub fn create_fiber_ex<S: Fibered>(state: &mut S, (commit, reserve, flags, start, parameter): (DataLength, DataLength, Flags, Va, Va)) -> Result<Answer, Halt> {
    let asked = StackSizes { reserve: reserve.0, commit: commit.0 };
    let (floats, len) = match (floats(flags), reservation(sizes(state.stack_sizes(), asked), Asked::Commit(0))) {
        (Ok(floats), Ok(len)) => (floats, len),
        (Err(error), _) | (Ok(_), Err(error)) => return Ok(Answer::fail(error, 0)),
    };
    let Some(allocation) = state.reserve(len)? else { return Ok(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0)) };
    let Some(made) = record(state, parameter)? else {
        state.unmap(allocation)?;
        return Ok(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0));
    };
    let stack = Stack { allocation, top: At { base: allocation.get(), offset: len.get() }.address(), limit: allocation.get() };
    let begin = Begin { start: start.get(), parameter: parameter.get(), stack };
    state.fibers().known.insert(made, Fiber { floats, place: Place::Fresh(begin) });
    Ok(Answer::new(made))
}

/// `IsThreadAFiber()`: 今のスレッドがファイバーなら TRUE、他は FALSE。
///
/// # 契約
/// - 後: 上の通りで、最後のエラーは変えない @test(any_switches_give_every_fiber_back_its_own_state) @test(sake::guests fiber::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub fn is_thread_a_fiber<S: Fibered>(state: &mut S, (): ()) -> Result<Answer, Halt> {
    let thread = state.thread();
    Ok(Answer::new(if state.fibers().current(thread).is_some() { TRUE } else { FALSE }))
}

/// `DeleteFiber` の続き。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deleting {
    /// 今のファイバー自身。スレッドを終了コード 1 で終える。
    EndsThread,
    /// FLS の後始末 (無いこともある) を順に呼んでから、[`discard`] で放す。
    Cleans(Vec<Cleanup>),
}

/// `DeleteFiber(lpFiber)`: 記録 `record` のファイバーを消し始める。
///
/// # 契約
/// - 拒む: 知らない番地と、他のスレッドの上で動いているファイバーは扱わない
/// - 後: 今のファイバーなら何も変えず、他は FLS の欄を空にしてその後始末 @test(any_switches_give_every_fiber_back_its_own_state) @test(sake::guests fiber::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn delete_fiber<S: Fibered>(state: &mut S, record: Va) -> Result<Deleting, Halt> {
    let thread = state.thread();
    match state.fibers().standing(thread, record.get()) {
        None => Err(Halt::Refused(Kernel32Case::FiberUnknown.into())),
        Some(Standing::Elsewhere) => Err(Halt::Refused(Kernel32Case::FiberElsewhere.into())),
        Some(Standing::Current) => Ok(Deleting::EndsThread),
        Some(Standing::Ready | Standing::Ended) => Ok(Deleting::Cleans(state.fls().fiber_ends(record.get()))),
    }
}

/// FLS の後始末を終えたファイバー `record` の、スタックと記録を放す。
///
/// # 契約
/// - 拒む: 後始末の間に、ファイバーが動き始めたか消えた
/// - 後: ファイバーは無く、スタックと記録は放してある @test(any_switches_give_every_fiber_back_its_own_state) @test(sake::guests fiber::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、放せない内部の障害。
pub fn discard<S: Fibered>(state: &mut S, record: Va) -> Result<Answer, Halt> {
    let record = record.get();
    let fiber = state.fibers().known.remove(&record).ok_or(Halt::Refused(Kernel32Case::FiberUnknown.into()))?;
    match fiber.place {
        Place::Running => return Err(Halt::Refused(Kernel32Case::FiberElsewhere.into())),
        Place::Fresh(begin) => state.unmap(begin.stack.allocation)?,
        Place::Asleep(asleep) => state.unmap(asleep.stack.allocation)?,
        Place::Ended => {}
    }
    give(state, record)?;
    Ok(Answer::new(0))
}

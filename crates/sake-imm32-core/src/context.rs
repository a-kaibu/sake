//! IME の入力文脈 (imm32 の `ImmGetContext`・`ImmReleaseContext`・`ImmAssociateContext`)。
//!
//! 全て Windows 実機 (guest/immctx.golden) で測った:
//! - ImmGetContext は自分のスレッドのウィンドウに付いた入力文脈を返す。始めはスレッドの既定の入力文脈 (NULL でない)
//!   で、外したウィンドウは NULL。最後のエラーは変えない。
//! - ImmAssociateContext(ウィンドウ, 入力文脈) は前の入力文脈を返す。付ける入力文脈が前と違うときだけ最後のエラーを 0
//!   にし、同じなら変えない。ImmAssociateContext(NULL, NULL) は NULL を返して最後のエラーを変えない。
//! - ImmReleaseContext は TRUE を返し、最後のエラーを変えない (同じ入力文脈を二度返しても TRUE)。
//!
//! 入力文脈の番号そのものは Windows で決まらない (user のハンドル)。測ったのは NULL でないことと、同じスレッドで
//! 同じ値になることなので、スレッドごとに [`FIRST_CONTEXT`] から順に番号を振る。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{Himc, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::TRUE;

use crate::Imm32Case;
use crate::status::Status;
use crate::window::Imm;

/// 最初に作るスレッドの既定の入力文脈の番号。
pub const FIRST_CONTEXT: u32 = 0x0002_0001;

/// imm32 の状態。
#[derive(Debug, Default, Save)]
pub struct Contexts {
    /// スレッドごとの既定の入力文脈 (最初に要ったときに作る)。
    defaults: BTreeMap<ThreadId, u32>,
    /// 次に作る既定の入力文脈の番号から [`FIRST_CONTEXT`] を引いた数。
    made: u32,
    /// 入力文脈ごとの、書いた状態。無ければ [`Status::initial`]。
    pub(crate) statuses: BTreeMap<u32, Status>,
}

impl Contexts {
    /// スレッド `thread` の既定の入力文脈。まだ作っていなければ `None`。
    pub(crate) fn existing(&self, thread: ThreadId) -> Option<u32> {
        self.defaults.get(&thread).copied()
    }

    /// スレッド `thread` の既定の入力文脈。まだ無ければ作る。番号が尽きれば何も書かずに拒む。
    fn default_of(&mut self, thread: ThreadId) -> Result<u32, Imm32Case> {
        if let Some(context) = self.existing(thread) {
            return Ok(context);
        }
        let (Some(context), Some(next)) = (FIRST_CONTEXT.checked_add(self.made), self.made.checked_add(1)) else { return Err(Imm32Case::ContextsRunOut) };
        self.made = next;
        self.defaults.insert(thread, context);
        Ok(context)
    }
}

/// 呼んだスレッドのウィンドウ `hwnd` に今付いている入力文脈と、スレッドの既定の入力文脈。
fn window_context(state: &mut Imm<'_>, hwnd: Hwnd) -> Result<(u32, u32), Halt> {
    let Some(owner) = state.desk.thread_of(hwnd) else { return Err(Halt::Refused(Imm32Case::MissingWindow.into())) };
    if owner != state.thread {
        return Err(Halt::Refused(Imm32Case::OtherThreadsWindow.into()));
    }
    let default = state.contexts.default_of(owner).map_err(|case| Halt::Refused(case.into()))?;
    let current = state.desk.association(hwnd).absent(Absent::Unset, default);
    Ok((current, default))
}

/// `ImmGetContext(ウィンドウ)`。ウィンドウに今付いている入力文脈 (外したなら NULL) を返し、最後のエラーは変えない。
///
/// # Errors
///
/// 無いウィンドウ、他のスレッドのウィンドウ、番号が尽きた。
///
/// # 契約
/// - 後: guest/immctx.golden の get・get_detached・get_attached @test(sake::guests immctx::the_default_host_matches_windows)
pub fn imm_get_context(mut state: Imm<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    let (current, _) = window_context(&mut state, hwnd)?;
    Ok(Answer::new(current))
}

/// `ImmReleaseContext(ウィンドウ, 入力文脈)`。TRUE を返し、最後のエラーは変えない。
///
/// # Errors
///
/// [`imm_get_context`] の拒むものと、スレッドの既定の他の入力文脈。
///
/// # 契約
/// - 後: guest/immctx.golden の release・release_again @test(sake::guests immctx::the_default_host_matches_windows)
pub fn imm_release_context(mut state: Imm<'_>, (hwnd, context): (Hwnd, Himc)) -> Result<Answer, Halt> {
    let (_, default) = window_context(&mut state, hwnd)?;
    if context.0 != default {
        return Err(Halt::Refused(Imm32Case::UnknownContext.into()));
    }
    Ok(Answer::new(TRUE))
}

/// `ImmAssociateContext(ウィンドウ, 入力文脈)`。前の入力文脈を返し、違う入力文脈を付けるときだけ付け替えて最後のエラーを 0 にする。
/// NULL のウィンドウに NULL は NULL を返して何も変えない。
///
/// # Errors
///
/// NULL のウィンドウに NULL でない入力文脈、[`imm_get_context`] の拒むもの、NULL と既定の他の入力文脈。
///
/// # 契約
/// - 後: guest/immctx.golden の detach・detach_again・attach・null_window @test(sake::guests immctx::the_default_host_matches_windows)
pub fn imm_associate_context(mut state: Imm<'_>, (hwnd, context): (Hwnd, Himc)) -> Result<Answer, Halt> {
    if hwnd.0 == 0 {
        if context.0 != 0 {
            return Err(Halt::Refused(Imm32Case::UnmeasuredNullWindow.into()));
        }
        return Ok(Answer::new(0));
    }
    let (current, default) = window_context(&mut state, hwnd)?;
    if context.0 != 0 && context.0 != default {
        return Err(Halt::Refused(Imm32Case::UnknownContext.into()));
    }
    if current == context.0 {
        return Ok(Answer::new(current));
    }
    state.desk.associate(hwnd, (context.0 != default).then_some(context.0));
    Ok(Answer::fail(WinError::SUCCESS, current))
}

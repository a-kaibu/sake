//! 文脈を扱う wgl の関数。

use kome::ThreadId;
use sake_gdi32_core::dc::Hgdi;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Coord, Extent, GlBits};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::Driver;
use crate::cases::GlCase;
use crate::enable::Mask;
use crate::held::ContextHandle;
use crate::hint::HintRect;
use crate::list::Making;
use crate::surface::{self, Aim, Refused, Unmeasured};

#[cfg(test)]
mod tests;

/// 描画の文脈のハンドル (HGLRC)。
#[derive(Clone, Copy, Debug)]
pub struct Hglrc(pub u32);

impl sake_winapi::args::FromArg for Hglrc {
    fn from_arg(raw: u32) -> Self {
        Hglrc(raw)
    }
}

sake_winapi::portable_low!(Hglrc);

/// wgl の関数の借りる状態。
#[derive(Debug)]
pub struct Wgl<'a> {
    /// opengl32 の状態。
    pub driver: &'a mut Driver,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// ドライバーのある機械 (2.x) か。
    pub exact: bool,
}

/// 失敗の理由にする最後のエラー。
///
/// # 契約
/// - 後: Windows の番号 @test(sake::guests wglctx::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
#[must_use]
pub const fn win_error(refused: Refused) -> WinError {
    match refused {
        Refused::InvalidHandle => WinError::INVALID_HANDLE,
        Refused::NotSupported => WinError::NOT_SUPPORTED,
        Refused::InvalidParameter => WinError::INVALID_PARAMETER,
        Refused::InvalidPixelFormat => WinError::code::<2000>(),
        Refused::InvalidFlags => WinError::INVALID_FLAGS,
        Refused::InvalidFunction => WinError::INVALID_FUNCTION,
        Refused::Busy => WinError::code::<170>(),
        Refused::EndedDc => WinError::code::<2004>(),
    }
}

/// 測っていない使い方を、止める訳にする。
#[must_use]
pub fn unmeasured(what: Unmeasured) -> Halt {
    Halt::Refused(match what {
        Unmeasured::EndedDc => GlCase::EndedDc,
        Unmeasured::CopyFromOtherThread => GlCase::CopyFromOtherThread,
        Unmeasured::ShareWithItself => GlCase::ShareWithItself,
    }.into())
}

/// 文脈の答えを、関数の答えにする。
#[must_use]
pub const fn reply(answer: surface::Answer) -> Answer {
    match answer.error {
        Some(refused) => Answer::fail(win_error(refused), answer.value),
        None => Answer::new(answer.value),
    }
}

/// DC が何かを殻に尋ねる頼み。ウィンドウの全体の DC は `None`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AimOf(pub Hgdi);

impl Ask for AimOf {
    type Reply = Option<Aim>;
}

fn seen(aim: Option<Aim>) -> Result<Aim, Halt> {
    aim.ok_or(Halt::Refused(GlCase::WholeWindowDc.into()))
}

/// wglCreateContext。
#[derive(Debug)]
pub struct CreateContext;

impl Operation for CreateContext {
    type Args = (Hgdi,);
    type State<'a> = Wgl<'a>;
    type Ask = AimOf;
    type Next = ();

    fn start(_state: Wgl<'_>, (dc,): (Hgdi,)) -> Result<Step<AimOf, ()>, Halt> {
        Ok(Step::Ask(AimOf(dc), ()))
    }

    fn resume(state: Wgl<'_>, (): (), aim: Option<Aim>) -> Result<Step<AimOf, ()>, Halt> {
        Ok(Step::Done(reply(state.driver.create(seen(aim)?)?)))
    }
}

/// wglMakeCurrent。
#[derive(Debug)]
pub struct MakeCurrent;

impl Operation for MakeCurrent {
    type Args = (Hgdi, Hglrc);
    type State<'a> = Wgl<'a>;
    type Ask = AimOf;
    type Next = (Hgdi, u32);

    fn start(_state: Wgl<'_>, (dc, context): (Hgdi, Hglrc)) -> Result<Step<AimOf, (Hgdi, u32)>, Halt> {
        Ok(Step::Ask(AimOf(dc), (dc, context.0)))
    }

    fn resume(state: Wgl<'_>, (dc, context): (Hgdi, u32), aim: Option<Aim>) -> Result<Step<AimOf, (Hgdi, u32)>, Halt> {
        let answer = state.driver.make_current(state.thread, dc, seen(aim)?, ContextHandle(context))?;
        if let Some((context, _)) = state.driver.current_state(state.thread) {
            context.groups.exact = state.exact;
        }
        Ok(Step::Done(reply(answer)))
    }
}

/// `wglDeleteContext(context)`。
///
/// # Errors
///
/// 無い。
pub fn delete_context(state: Wgl<'_>, (context,): (Hglrc,)) -> Result<Answer, Halt> {
    Ok(reply(state.driver.delete(state.thread, ContextHandle(context.0))))
}

/// `wglCopyContext(from, to, mask)`。
///
/// # Errors
///
/// 扱わない使い方。
pub fn copy_context(state: Wgl<'_>, (from, to, mask): (Hglrc, Hglrc, GlBits)) -> Result<Answer, Halt> {
    Ok(reply(state.driver.copy(state.thread, (ContextHandle(from.0), ContextHandle(to.0)), Mask(mask.0))?))
}

/// `wglShareLists(from, to)`。
///
/// # Errors
///
/// 扱わない使い方。
pub fn share_lists(state: Wgl<'_>, (from, to): (Hglrc, Hglrc)) -> Result<Answer, Halt> {
    Ok(reply(state.driver.share((ContextHandle(from.0), ContextHandle(to.0)))?))
}

/// `wglGetCurrentContext()`。最後のエラーは変えない。
///
/// # Errors
///
/// 無い。
pub fn get_current_context(state: Wgl<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(state.driver.current(state.thread).map(|current| current.context.0).absent(Absent::Unset, 0)))
}

/// `wglGetCurrentDC()`。最後のエラーは変えない。
///
/// # Errors
///
/// 無い。
pub fn get_current_dc(state: Wgl<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(state.driver.current(state.thread).map(|current| current.dc.0).absent(Absent::Unset, 0)))
}

/// `glAddSwapHintRectWIN(x, y, width, height)`。取っておくだけのリストを作っている間は、行いもせず、リストにも入らない。
///
/// # Errors
///
/// 無い。
pub fn add_swap_hint_rect(state: Wgl<'_>, (Coord(x), Coord(y), Extent(width), Extent(height)): (Coord, Coord, Extent, Extent)) -> Result<Answer, Halt> {
    let now = state.driver.current_state(state.thread).is_some_and(|(context, _)| match context.outside() {
        Ok(()) => context.draft.as_ref().is_none_or(|draft| draft.detached || matches!(draft.making, Making::Perform)),
        Err(error) => {
            context.record(error);
            false
        }
    });
    if now {
        state.driver.hint(state.thread, HintRect { x, y, width, height });
    }
    Ok(Answer::new(0))
}

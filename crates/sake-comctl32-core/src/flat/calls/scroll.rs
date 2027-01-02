//! 平らなスクロールバーの性質・範囲・位置の関数。

use sake_save::Save;
use sake_winapi::args::{Bool32, Hwnd, Index, ScrollBar};
use sake_winapi::portable::MessageLparam;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Flats, Request, ScrollInfo, Told, mismatched};
use crate::cases::Comctl32Case;
use crate::flat::{Setting, Window, prop_answer};

/// `FlatSB_SetScrollProp` の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Propping {
    hwnd: Hwnd,
    index: u32,
    value: u32,
}

/// `FlatSB_SetScrollProp(ウィンドウ, 性質, 値, 描き直すか)`。版 6 は何もせず 0。版 5.82 は [`prop_answer`]。最後のエラーは変えない。
pub struct SetScrollProp;

impl Operation for SetScrollProp {
    type Args = (Hwnd, Index, MessageLparam, Bool32);
    type State<'a> = Flats<'a>;
    type Ask = Request;
    type Next = Propping;

    fn start(_: Flats<'_>, (hwnd, index, value, _): Self::Args) -> Result<Step<Request, Propping>, Halt> {
        // 性質の値は色か様式で、32 ビット。
        let value = u32::try_from(value.0).map_err(|_| Halt::Refused(Comctl32Case::FlatOtherProperty.into()))?;
        Ok(Step::Ask(Request::Version6, Propping { hwnd, index: index.0, value }))
    }

    fn resume(mut state: Flats<'_>, Propping { hwnd, index, value }: Propping, reply: Told) -> Result<Step<Request, Propping>, Halt> {
        let Told::Version6(version6) = reply else { return Err(mismatched()) };
        let window = Window { version6, initialized: state.installed(hwnd).is_some_and(|installed| installed.active) };
        let answer = prop_answer(window, index).ok_or(Halt::Refused(Comctl32Case::FlatOtherProperty.into()))?;
        state.adjust(hwnd);
        if let Some(flat) = state.windows.get_mut(&hwnd).filter(|flat| flat.active && !version6) {
            flat.props = flat.props.with(Setting { index, value });
        }
        Ok(Step::Done(Answer::new(answer)))
    }
}

/// `FlatSB_SetScrollInfo(ウィンドウ, バー, SCROLLINFO, 描き直すか)`。user32 の `SetScrollInfo` と同じ。
pub struct SetScrollInfo;

impl Operation for SetScrollInfo {
    type Args = ScrollInfo;
    type State<'a> = Flats<'a>;
    type Ask = Request;
    type Next = ();

    fn start(mut state: Flats<'_>, args: ScrollInfo) -> Result<Step<Request, ()>, Halt> {
        state.adjust(args.0);
        Ok(Step::Ask(Request::SetScrollInfo(args), ()))
    }

    fn resume(_: Flats<'_>, (): (), _: Told) -> Result<Step<Request, ()>, Halt> {
        Err(mismatched())
    }
}

/// `FlatSB_GetScrollPos` の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Positioning {
    /// 版を尋ねた。
    Version(Hwnd, u32),
    /// user32 に任せた。
    Handed,
}

/// `FlatSB_GetScrollPos(ウィンドウ, バー)`。版 6 と版 5.82 の差し替えていないウィンドウは user32 の `GetScrollPos` と同じ。版 5.82 の差し替えた
/// ウィンドウはスクロールバーの位置で (置ける範囲は位置 0 だけなので 0)、最後のエラーは変えない。その `SB_HORZ`・`SB_VERT` の他と、無いウィンドウは
/// 扱わない。
pub struct GetScrollPos;

impl Operation for GetScrollPos {
    type Args = (Hwnd, ScrollBar);
    type State<'a> = Flats<'a>;
    type Ask = Request;
    type Next = Positioning;

    fn start(state: Flats<'_>, (hwnd, bar): (Hwnd, ScrollBar)) -> Result<Step<Request, Positioning>, Halt> {
        if !state.installed(hwnd).is_some_and(|installed| installed.active) {
            return Ok(Step::Ask(Request::ScrollPos((hwnd, bar)), Positioning::Handed));
        }
        Ok(Step::Ask(Request::Version6, Positioning::Version(hwnd, bar.0)))
    }

    fn resume(_: Flats<'_>, next: Positioning, reply: Told) -> Result<Step<Request, Positioning>, Halt> {
        match (next, reply) {
            (Positioning::Version(_, bar), Told::Version6(false)) => {
                if bar > 1 {
                    return Err(Halt::Refused(Comctl32Case::FlatPositionBar.into()));
                }
                Ok(Step::Done(Answer::new(0)))
            }
            (Positioning::Version(..) | Positioning::Handed, _) => Err(mismatched()),
        }
    }
}

//! `EnumDisplayMonitors` (DC 無し)。画面の矩形と範囲の重なりが空でなければ呼び返しを一度 (画面、NULL、重なり、データ) 呼び、呼び返しの
//! 答えをそのまま返す。重なりが空 (逆さの範囲も) なら呼ばずに TRUE。最後のエラーは変えない (Windows 実機 guest/monitors.golden)。

use sake_core::end::Case;
use sake_geom::Rect;
use sake_winapi::args::{Hdc, Param};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::TRUE;

use super::{View, clipped, screen_rect};
use crate::cases::User32Case;

/// 呼び返しを呼ぶ頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visit {
    /// 呼び返し。
    pub target: Va,
    /// 範囲と画面の重なり。
    pub rect: Rect<i32>,
    /// データ。
    pub data: u32,
}

impl Ask for Visit {
    type Reply = u32;
}

/// `EnumDisplayMonitors`。
pub struct EnumDisplayMonitors;

impl Operation for EnumDisplayMonitors {
    type Args = (Hdc, Va, Va, Param);
    type State<'a> = View<'a>;
    type Ask = Visit;
    type Next = ();

    fn start(mut view: View<'_>, (dc, clip, target, data): (Hdc, Va, Va, Param)) -> Result<Step<Visit, ()>, Halt> {
        if dc.0 != 0 {
            return Err(Halt::Refused(Case::from(User32Case::EnumWithDc)));
        }
        let screen = screen_rect(view.screen);
        let rect = if clip.get() == 0 {
            screen
        } else {
            let [left, top, right, bottom] = view.guest.words::<4>(clip)?.map(u32::cast_signed);
            let Some(rect) = clipped(screen, Rect { left, top, right, bottom }) else { return Ok(Step::Done(Answer::new(TRUE))) };
            rect
        };
        Ok(Step::Ask(Visit { target, rect, data: data.0 }, ()))
    }

    fn resume(_: View<'_>, (): (), result: u32) -> Result<Step<Visit, ()>, Halt> {
        Ok(Step::Done(Answer::new(result)))
    }
}

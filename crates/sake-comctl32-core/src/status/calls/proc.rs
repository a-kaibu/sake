//! StatusProc のメッセージの振り分け。

use sake_winapi::args::{Hwnd, MessageNumber};
use sake_winapi::portable::{MessageLparam, MessageWparam};
use sake_winapi::step::Operation;

use super::{Bars, Function, Next, Procedure, Request, Surface, Told, ask, creating, done, drawing, held, parts, refused, settle};
use crate::cases::Comctl32Case;
use super::super::{on_grip, point_of};

const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_MOVE: u32 = 0x0003;
const WM_SIZE: u32 = 0x0005;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SHOWWINDOW: u32 = 0x0018;
const WM_SETFONT: u32 = 0x0030;
const WM_GETFONT: u32 = 0x0031;
const WM_WINDOWPOSCHANGING: u32 = 0x0046;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_STYLECHANGING: u32 = 0x007C;
const WM_STYLECHANGED: u32 = 0x007D;
const WM_NCCREATE: u32 = 0x0081;
const WM_NCDESTROY: u32 = 0x0082;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCHITTEST: u32 = 0x0084;
const WM_NCPAINT: u32 = 0x0085;
const WM_UAHDESTROYWINDOW: u32 = 0x0090;
const SB_SETPARTS: u32 = 0x0404;
const SB_GETPARTS: u32 = 0x0406;
const SB_GETBORDERS: u32 = 0x0407;
const SB_GETRECT: u32 = 0x040A;
const SB_SETTEXTW: u32 = 0x040B;
const SB_GETTEXTLENGTHW: u32 = 0x040C;
const SB_GETTEXTW: u32 = 0x040D;
const SB_ISSIMPLE: u32 = 0x040E;
/// HTBOTTOMRIGHT。
const HTBOTTOMRIGHT: u32 = 17;

/// msctls_statusbar32 の手続き。
pub struct StatusProc;

impl Operation for StatusProc {
    type Args = (Hwnd, MessageNumber, MessageWparam, MessageLparam);
    type State<'a> = Bars<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut state: Bars<'_>, (hwnd, number, wparam, lparam): Self::Args) -> Procedure {
        // 32 ビットの呼び出しの引数は下の語が値。
        let (message, value, pointer) = (number.0, sake_num::low_word(wparam.0), sake_num::low_word(lparam.0));
        match message {
            WM_CREATE => creating::start(&mut state, hwnd, pointer),
            WM_NCDESTROY => match state.bars.remove(&hwnd.0) {
                Some(bar) if !bar.lent => ask(Request::DeleteFont(bar.font), Next::Answered(0)),
                Some(_) | None => done(0),
            },
            WM_NCCREATE | WM_NCCALCSIZE | WM_NCPAINT | WM_DESTROY | WM_MOVE | WM_SHOWWINDOW | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_STYLECHANGING | WM_STYLECHANGED | WM_UAHDESTROYWINDOW => {
                ask(Request::Call(Function::DefaultProcedure, vec![hwnd.0, message, value, pointer]), Next::Defaulted)
            }
            WM_NCHITTEST => {
                held(state.bars, hwnd)?;
                ask(Request::Facts(hwnd), Next::Hitting(hwnd, value, pointer))
            }
            WM_SIZE => {
                held(state.bars, hwnd)?;
                ask(Request::Facts(hwnd), Next::Settling(hwnd))
            }
            WM_PAINT if value == 0 => {
                held(state.bars, hwnd)?;
                ask(Request::Allocate(drawing::PAINTSTRUCT), Next::Allocated(hwnd))
            }
            WM_PAINT => ask(Request::Facts(hwnd), Next::Facing(super::Painting { hwnd, dc: value, surface: Surface::Given })),
            WM_ERASEBKGND if value != 0 => ask(Request::Facts(hwnd), Next::Erasing(hwnd, value)),
            WM_SETFONT => {
                if value == 0 {
                    return Err(refused(Comctl32Case::StatusMessage));
                }
                ask(Request::Metrics(value), Next::Refonting(hwnd, value))
            }
            WM_GETFONT => done(held(state.bars, hwnd)?.font),
            SB_SETPARTS => parts::set(&mut state, hwnd, value, pointer),
            SB_GETPARTS => parts::ends(&mut state, hwnd, value, pointer),
            SB_GETBORDERS if value == 0 => {
                held(state.bars, hwnd)?;
                parts::write(&mut state.guest, pointer, super::super::BORDERS)?;
                done(1)
            }
            SB_GETRECT => ask(Request::Facts(hwnd), Next::Locating(hwnd, value, pointer)),
            SB_SETTEXTW => parts::set_text(&mut state, hwnd, value, pointer),
            SB_GETTEXTLENGTHW if pointer == 0 => parts::text(&mut state, hwnd, value, None),
            SB_GETTEXTW => parts::text(&mut state, hwnd, value, Some(pointer)),
            SB_ISSIMPLE => {
                held(state.bars, hwnd)?;
                done(0)
            }
            _ => Err(refused(Comctl32Case::StatusMessage)),
        }
    }

    fn resume(mut state: Bars<'_>, next: Next, reply: Told) -> Procedure {
        match (next, reply) {
            (Next::Defaulted, Told::Value(value)) | (Next::Answered(value), Told::Value(_) | Told::Done) => done(value),
            (Next::Creating(creation), Told::Facts(facts)) => creating::faced(creation, facts),
            (Next::Hitting(hwnd, value, pointer), Told::Facts(facts)) => {
                let facts = facts.ok_or_else(|| refused(Comctl32Case::StatusWindow))?;
                let parent = facts.parent.ok_or_else(|| refused(Comctl32Case::StatusWindow))?;
                let grip = held(state.bars, hwnd)?.grip(parent.style).ok_or_else(|| refused(Comctl32Case::StatusMessage))?;
                if on_grip(facts.window, point_of(pointer), grip) {
                    return done(HTBOTTOMRIGHT);
                }
                ask(Request::Call(Function::DefaultProcedure, vec![hwnd.0, WM_NCHITTEST, value, pointer]), Next::Defaulted)
            }
            (Next::Versioned(creation), Told::Version6(version6)) => ask(Request::CreateFont, Next::Fonted(creation, version6)),
            (Next::Fonted(creation, version6), Told::Value(font)) => ask(Request::Metrics(font), Next::Measured(creation, version6, font)),
            (Next::Measured(creation, version6, font), Told::Metrics { tall, leading }) => {
                Ok(creating::keep(state.bars, creation, version6, font, super::super::Letters { tall, leading }))
            }
            (Next::Notified(hwnd), Told::Value(_)) => {
                held(state.bars, hwnd)?;
                ask(Request::Facts(hwnd), Next::Settling(hwnd))
            }
            (Next::Settling(hwnd) | Next::Refonted(hwnd), Told::Facts(facts)) => settle(state.bars, hwnd, facts),
            (Next::Refonting(hwnd, font), Told::Metrics { tall, leading }) => creating::refont(state.bars, hwnd, font, super::super::Letters { tall, leading }),
            (Next::Refonted(hwnd), Told::Done) => creating::refonted(state.bars, hwnd),
            (Next::Locating(hwnd, index, out), Told::Facts(facts)) => parts::rectangle(&mut state, hwnd, (index, out), facts),
            (Next::Erasing(hwnd, dc), Told::Facts(facts)) => drawing::erase(state.bars, hwnd, dc, facts),
            (next, reply) => drawing::painting(state.bars, next, reply),
        }
    }
}

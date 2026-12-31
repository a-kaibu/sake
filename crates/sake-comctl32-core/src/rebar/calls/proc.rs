//! RebarProc のメッセージの振り分け。

use sake_geom::Rect;
use sake_winapi::args::{Hwnd, MessageNumber};
use sake_winapi::guest::Va;
use sake_winapi::portable::{MessageLparam, MessageWparam};
use sake_winapi::step::Operation;

use super::bands::{self, Measure};
use super::{Function, Next, Procedure, Rebars, Request, Seen, Told, ask, done, held, lacking, message, mismatched, painting, refused, walk};
use super::super::{Rebar, framed, paint, style};
use crate::cases::Comctl32Case;

const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_MOVE: u32 = 0x0003;
const WM_SIZE: u32 = 0x0005;
const WM_GETTEXT: u32 = 0x000D;
const WM_PAINT: u32 = 0x000F;
const WM_DRAWITEM: u32 = 0x002B;
const WM_MEASUREITEM: u32 = 0x002C;
const WM_SETCURSOR: u32 = 0x0020;
const WM_CONTEXTMENU: u32 = 0x007B;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_NOTIFY: u32 = 0x004E;
const WM_COMMAND: u32 = 0x0111;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SHOWWINDOW: u32 = 0x0018;
const WM_WINDOWPOSCHANGING: u32 = 0x0046;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_NOTIFYFORMAT: u32 = 0x0055;
const WM_STYLECHANGING: u32 = 0x007C;
const WM_STYLECHANGED: u32 = 0x007D;
const WM_NCCREATE: u32 = 0x0081;
const WM_NCDESTROY: u32 = 0x0082;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCPAINT: u32 = 0x0085;
const WM_NCHITTEST: u32 = 0x0084;
const WM_UAHDESTROYWINDOW: u32 = 0x0090;
const WM_PARENTNOTIFY: u32 = 0x0210;
/// NF_QUERY。
const NF_QUERY: u32 = 3;
const RB_SETBARINFO: u32 = 0x0404;
const RB_GETRECT: u32 = 0x0409;
const RB_INSERTBANDW: u32 = 0x040A;
const RB_GETBANDCOUNT: u32 = 0x040C;
const RB_GETROWCOUNT: u32 = 0x040D;
const RB_GETROWHEIGHT: u32 = 0x040E;
const RB_GETBARHEIGHT: u32 = 0x041B;
const RB_GETBANDINFOW: u32 = 0x041C;

/// ReBarWindow32 の手続き。
pub struct RebarProc;

impl Operation for RebarProc {
    type Args = (Hwnd, MessageNumber, MessageWparam, MessageLparam);
    type State<'a> = Rebars<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut state: Rebars<'_>, (hwnd, number, wparam, lparam): Self::Args) -> Procedure {
        // 32 ビットの呼び出しの引数は下の語が値。
        let (message_number, value, pointer) = (number.0, sake_num::low_word(wparam.0), sake_num::low_word(lparam.0));
        match message_number {
            WM_NCCREATE => {
                let [_, _, _, _, _, _, _, _, created, _, _, _] = state.guest.words::<12>(Va::new(pointer))?;
                ask(Request::Version6, Next::Born(hwnd, value, pointer, created))
            }
            WM_NCCALCSIZE => ask(Request::Seen(hwnd), Next::Framing(pointer)),
            WM_CREATE => ask(Request::Seen(hwnd), Next::Creating(hwnd)),
            WM_NCDESTROY => {
                state.bars.remove(&hwnd.0);
                done(0)
            }
            WM_DESTROY | WM_MOVE | WM_GETTEXT | WM_SHOWWINDOW | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_NOTIFYFORMAT | WM_STYLECHANGING | WM_STYLECHANGED | WM_UAHDESTROYWINDOW | WM_PARENTNOTIFY | WM_SETCURSOR | WM_CONTEXTMENU | WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN => {
                ask(Request::Call(Function::DefaultProcedure, vec![hwnd.0, message_number, value, pointer]), Next::Defaulted)
            }
            WM_SIZE => walk::arrange(hwnd, true, 0),
            WM_COMMAND | WM_DRAWITEM | WM_MEASUREITEM | WM_NOTIFY => ask(Request::Seen(hwnd), Next::Forwarding(message_number, value, pointer)),
            WM_NCHITTEST => painting::tested(state.bars, hwnd, pointer),
            WM_RBUTTONUP => painting::released(state.bars, hwnd, (value, pointer)),
            WM_NCPAINT => painting::border(state.bars, hwnd, (value, pointer)),
            WM_ERASEBKGND if value != 0 => painting::erase(state.bars, hwnd, value),
            WM_PAINT if value == 0 => painting::paint(state.bars, hwnd),
            // 帯の絵は WM_ERASEBKGND が描くので、DC への WM_PAINT は何も描かない。
            WM_PAINT => {
                held(state.bars, hwnd)?;
                done(0)
            }
            RB_SETBARINFO if value == 0 => bands::set_information(&mut state, hwnd, pointer),
            RB_INSERTBANDW => bands::insert(&mut state, hwnd, value, pointer),
            RB_GETRECT => bands::rectangle(&mut state, hwnd, value, pointer),
            RB_GETBANDINFOW => bands::band(&mut state, hwnd, value, pointer),
            RB_GETBANDCOUNT => bands::measure(state.bars, hwnd, Measure::Bands),
            RB_GETROWCOUNT => bands::measure(state.bars, hwnd, Measure::Rows),
            RB_GETROWHEIGHT => bands::measure(state.bars, hwnd, Measure::RowHeight(value)),
            RB_GETBARHEIGHT => bands::measure(state.bars, hwnd, Measure::BarHeight),
            _ => Err(message()),
        }
    }

    fn resume(mut state: Rebars<'_>, next: Next, reply: Told) -> Procedure {
        match (next, reply) {
            (Next::Defaulted, Told::Value(value)) => done(value),
            (Next::Notified, Told::Value(_)) => done(0),
            (Next::Erased, Told::Done) => done(1),
            (Next::Born(hwnd, value, structure, created), Told::Yes(version6)) => born(hwnd, (value, structure), created, version6),
            (Next::Restyled(hwnd, value, structure, version6), Told::Yes(true)) => {
                state.bars.insert(hwnd.0, Rebar { version6, ..Rebar::default() });
                ask(Request::Call(Function::DefaultProcedure, vec![hwnd.0, WM_NCCREATE, value, structure]), Next::Defaulted)
            }
            (Next::Restyled(..), Told::Yes(false)) => Err(lacking()),
            (Next::Creating(hwnd), Told::Seen(seen)) => {
                let parent = seen.ok_or_else(lacking)?.parent;
                ask(Request::Call(Function::Send, vec![parent.0, WM_NOTIFYFORMAT, hwnd.0, NF_QUERY]), Next::Notified)
            }
            (Next::Framing(pointer), Told::Seen(seen)) => calculated(&mut state, pointer, seen),
            (Next::Parented(hwnd, band), Told::Parent(parent)) => bands::parented(state.bars, hwnd, band, parent),
            (Next::Checked(hwnd, band), Told::Yes(true)) => ask(Request::Adopt { child: Hwnd(band.child), parent: hwnd }, Next::Adopted(hwnd, band)),
            (Next::Checked(..), Told::Yes(false)) => Err(message()),
            (Next::Adopted(hwnd, band), Told::Done) => bands::added(state.bars, hwnd, band),
            (Next::Arranging(hwnd, sized, answer), Told::Seen(seen)) => walk::arranged(state.bars, hwnd, (sized, answer), seen),
            (Next::Stepping(walking), Told::Seen(seen)) => walk::stepped(state.bars, walking, seen),
            (Next::Stepped(walking), Told::Value(_) | Told::Done) => walk::next(walking),
            (Next::Blocked(walking, band, parent, id), Told::Value(header)) => walk::send(walking, band, (parent, id), header),
            (Next::Sent(walking, header, band), Told::Value(_)) => walk::sent(&mut state.guest, walking, header, band),
            (Next::Returned(walking, index, rect), Told::Done) => walk::place(state.bars, walking, index, rect),
            (Next::Erasing(hwnd, dc), Told::Client(size)) => erase(state.bars, hwnd, dc, size),
            // WM_NOTIFY は親の答えを返し、WM_COMMAND と WM_DRAWITEM と WM_MEASUREITEM は親の答えによらず 0 (guest/rebarshow.golden の around)。
            (Next::Forwarding(number, wparam, lparam), Told::Seen(seen)) => {
                let parent = seen.ok_or_else(lacking)?.parent;
                let after = if number == WM_NOTIFY { Next::Defaulted } else { Next::Notified };
                ask(Request::Call(Function::Send, vec![parent.0, number, wparam, lparam]), after)
            }
            (Next::Screen(screen), reply) => painting::step(&mut state, screen, reply),
            _ => Err(mismatched()),
        }
    }
}

/// WM_NCCREATE: 版 6 は WS_BORDER を外して DefWindowProcW に渡す。
///
/// # 契約
/// - 拒む: 記録していない様式
/// - 後: ウィンドウの様式を外す問い @test(sake::guests rebar::the_default_host_matches_windows) @test(sake::guests rebar6::the_default_host_matches_windows)
fn born(hwnd: Hwnd, (value, structure): (u32, u32), created: u32, version6: bool) -> Procedure {
    let kept = style(created, version6).ok_or_else(|| refused(Comctl32Case::RebarStyle))?;
    ask(Request::Restyle { hwnd, created, kept }, Next::Restyled(hwnd, value, structure, version6))
}

/// WM_NCCALCSIZE: `pointer` の矩形を枠の内側にする。
///
/// # 契約
/// - 拒む: 子でないウィンドウ、書けない番地
/// - 失敗: 読めない番地
/// - 後: 枠の内側を書いて 0 @test(sake::guests rebar::the_default_host_matches_windows)
fn calculated(state: &mut Rebars<'_>, pointer: u32, seen: Option<Seen>) -> Procedure {
    let style = seen.ok_or_else(lacking)?.style;
    let [left, top, right, bottom] = state.guest.words::<4>(Va::new(pointer))?.map(u32::cast_signed);
    let inner = framed(Rect { left, top, right, bottom }, style);
    let bytes = [inner.left, inner.top, inner.right, inner.bottom].map(|value| value.cast_unsigned().to_le_bytes()).concat();
    state.guest.write(Va::new(pointer), &bytes).map_err(|_| message())?;
    done(0)
}

/// WM_ERASEBKGND (wParam の DC): 帯の地を描いて TRUE。
///
/// # 契約
/// - 拒む: 無いウィンドウ、状態の無い帯、帯の無い ReBar
/// - 後: 地と線を DC に描く問い @test(sake::guests rebarpaint::the_default_host_matches_windows) @test(sake::guests rebarpaint6::the_default_host_matches_windows)
fn erase(bars: &mut sake_ordered::BTreeMap<u32, Rebar>, hwnd: Hwnd, dc: u32, size: Option<sake_geom::Size<i32>>) -> Procedure {
    let size = size.ok_or_else(message)?;
    let bar = held(bars, hwnd)?;
    let placed = bar.place(bar.laid);
    let fills = paint::erase(&placed, size, bar.version6).ok_or_else(message)?;
    ask(Request::Draw { dc, fills }, Next::Erased)
}

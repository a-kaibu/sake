//! ToolbarProc のメッセージの振り分け。

use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{Hwnd, MessageNumber};
use sake_winapi::guest::Va;
use sake_winapi::portable::{MessageLparam, MessageWparam};
use sake_winapi::step::Operation;

use super::{Aim, Bar, Bars, Creation, Function, Next, Procedure, Request, Seen, Told, ask, buttons, done, held, lacking, message, painting, refused, settling};
use super::super::{ENABLED, Enabling};
use super::super::notify;
use super::super::{Counted, PADDING, Styles, Toolbar, divided, flat, packed, style, told, button_bytes};
use crate::cases::Comctl32Case;

/// WM_CREATE・WM_DESTROY・WM_MOVE・WM_SIZE・WM_PAINT・WM_ERASEBKGND・WM_GETTEXT・WM_SHOWWINDOW。
const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_MOVE: u32 = 0x0003;
const WM_SIZE: u32 = 0x0005;
const WM_GETTEXT: u32 = 0x000D;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SHOWWINDOW: u32 = 0x0018;
const WM_CHILDACTIVATE: u32 = 0x0022;
const WM_SETFONT: u32 = 0x0030;
const WM_GETFONT: u32 = 0x0031;
const WM_WINDOWPOSCHANGING: u32 = 0x0046;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_STYLECHANGING: u32 = 0x007C;
const WM_STYLECHANGED: u32 = 0x007D;
const WM_SETCURSOR: u32 = 0x0020;
const WM_NCCREATE: u32 = 0x0081;
const WM_NCDESTROY: u32 = 0x0082;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCPAINT: u32 = 0x0085;
const WM_UAHDESTROYWINDOW: u32 = 0x0090;
const WM_PARENTNOTIFY: u32 = 0x0210;
/// GWL_STYLE (-16)。
const GWL_STYLE: u32 = 0xFFFF_FFF0;
/// WM_NOTIFYFORMAT と NF_QUERY。
const NOTIFY_FORMAT: u32 = 0x0055;
const NOTIFY_QUERY: u32 = 3;
const TB_ENABLEBUTTON: u32 = 0x0401;
const TB_ISBUTTONENABLED: u32 = 0x0409;
const TB_GETSTATE: u32 = 0x0412;
const TB_GETBUTTON: u32 = 0x0417;
const TB_BUTTONCOUNT: u32 = 0x0418;
const TB_GETITEMRECT: u32 = 0x041D;
const TB_BUTTONSTRUCTSIZE: u32 = 0x041E;
const TB_AUTOSIZE: u32 = 0x0421;
const TB_GETROWS: u32 = 0x0428;
const TB_SETIMAGELIST: u32 = 0x0430;
const TB_GETIMAGELIST: u32 = 0x0431;
const TB_GETSTYLE: u32 = 0x0439;
const TB_GETBUTTONSIZE: u32 = 0x043A;
const TB_GETTEXTROWS: u32 = 0x043D;
const TB_ADDBUTTONSW: u32 = 0x0444;
const TB_GETMAXSIZE: u32 = 0x0453;
const TB_GETEXTENDEDSTYLE: u32 = 0x0455;
const TB_GETPADDING: u32 = 0x0456;

/// ToolbarWindow32 の手続き。
pub struct ToolbarProc;

impl Operation for ToolbarProc {
    type Args = (Hwnd, MessageNumber, MessageWparam, MessageLparam);
    type State<'a> = Bars<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut state: Bars<'_>, (hwnd, number, wparam, lparam): Self::Args) -> Procedure {
        // メッセージの値と番地は下の語にある (64 ビットのプロセスでも番地は 32 ビットに収まる)。
        let (number, value, pointer) = (number.0, sake_num::low_word(wparam.0), sake_num::low_word(lparam.0));
        match number {
            WM_CREATE => {
                // CREATESTRUCT は user32 が 32 ビットの形で作る (x64 のプロセスでも)。
                let [_, _, _, _, _, _, _, _, created, _, _, _] = state.guest.words::<12>(Va::new(pointer))?;
                ask(Request::Version6, Next::Versioned(hwnd, created))
            }
            WM_NCCALCSIZE => ask(Request::Seen(hwnd), Next::Framing(pointer)),
            WM_NCDESTROY => match state.bars.remove(&hwnd.0) {
                Some(bar) if !bar.lent => ask(Request::DeleteFont(bar.font), Next::Answered(0)),
                Some(_) | None => done(0),
            },
            WM_STYLECHANGED if value == GWL_STYLE => {
                let at = pointer.checked_add(4).ok_or_else(message)?;
                let new = u32::from_le_bytes(state.guest.read(Va::new(at))?);
                held(state.bars, hwnd)?.style = new;
                ask(Request::Call(Function::DefaultProcedure, vec![hwnd.0, number, value, pointer]), Next::Defaulted)
            }
            WM_NCCREATE | WM_DESTROY | WM_MOVE | WM_GETTEXT | WM_CHILDACTIVATE | WM_SHOWWINDOW | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_STYLECHANGING | WM_STYLECHANGED | WM_UAHDESTROYWINDOW | WM_PARENTNOTIFY | NOTIFY_FORMAT | WM_SETCURSOR => {
                ask(Request::Call(Function::DefaultProcedure, vec![hwnd.0, number, value, pointer]), Next::Defaulted)
            }
            WM_SIZE => done(0),
            WM_NCPAINT => {
                held(state.bars, hwnd)?;
                ask(Request::Seen(hwnd), Next::Dividing(hwnd))
            }
            // x64 のプロセスの描画 (PAINTSTRUCT と NMTBCUSTOMDRAW の形が違う) は記録していない。
            WM_PAINT if state.word.is_wide() => Err(refused(Comctl32Case::ToolbarDraw)),
            WM_PAINT if value == 0 => {
                held(state.bars, hwnd)?;
                ask(Request::Allocate(painting::PAINTSTRUCT), Next::ScreenAllocated(hwnd))
            }
            WM_PAINT => {
                held(state.bars, hwnd)?;
                painting::start(hwnd, value, Aim::Sent)
            }
            // 版 6 の平らな帯は何も塗らず、平らでない帯はウィンドウの大きさを面の色で塗る (guest/toolbarshow6.golden)。
            WM_ERASEBKGND if value != 0 && held(state.bars, hwnd)?.state.version6 => ask(Request::Seen(hwnd), Next::Backing(value)),
            WM_ERASEBKGND if value != 0 && state.word.is_wide() => Err(refused(Comctl32Case::ToolbarDraw)),
            WM_ERASEBKGND if value != 0 => painting::start(hwnd, value, Aim::Erase),
            // 文字の大きさはボタンを足すときの書体で測るので、ボタンのある帯の書体の差し替えは記録していない。
            WM_SETFONT if value != 0 && held(state.bars, hwnd)?.state.buttons.is_empty() => {
                let bar = held(state.bars, hwnd)?;
                let (old, lent) = (core::mem::replace(&mut bar.font, value), core::mem::replace(&mut bar.lent, true));
                if lent { done(0) } else { ask(Request::DeleteFont(old), Next::Answered(0)) }
            }
            WM_GETFONT => done(held(state.bars, hwnd)?.font),
            TB_BUTTONSTRUCTSIZE if value == button_bytes(state.word) => {
                held(state.bars, hwnd)?.state.sized = true;
                done(0)
            }
            TB_SETIMAGELIST if value == 0 && held(state.bars, hwnd)?.state.system.is_none() => {
                if pointer == 0 {
                    return buttons::images(state.bars, hwnd, 0, None);
                }
                ask(Request::ImageSize(pointer), Next::Imaged(hwnd, pointer))
            }
            TB_GETIMAGELIST if value == 0 && held(state.bars, hwnd)?.state.system.is_none() => done(held(state.bars, hwnd)?.state.images),
            TB_ADDBUTTONSW => buttons::add(&mut state, hwnd, value, pointer),
            TB_AUTOSIZE => settling::settle(hwnd, Counted::Labels, 0),
            TB_BUTTONCOUNT => {
                let count = held(state.bars, hwnd)?.state.buttons.len();
                done(u32::try_from(count).map_err(|_| message())?)
            }
            TB_ENABLEBUTTON => {
                let on = sake_num::low_half(pointer) != 0;
                done(u32::from(held(state.bars, hwnd)?.state.enable(Enabling { command: value, on })))
            }
            TB_ISBUTTONENABLED => done(held(state.bars, hwnd)?.state.state_of(value).map(|found| u32::from(found & ENABLED)).absent(Absent::NotFound, u32::MAX)),
            TB_GETSTATE => done(held(state.bars, hwnd)?.state.state_of(value).map(u32::from).absent(Absent::NotFound, u32::MAX)),
            TB_GETBUTTON => buttons::button(&mut state, hwnd, value, pointer),
            TB_GETITEMRECT => ask(Request::Seen(hwnd), Next::Locating(hwnd, value, pointer)),
            TB_GETMAXSIZE => buttons::maximum(&mut state, hwnd, pointer),
            TB_GETBUTTONSIZE => done(packed(held(state.bars, hwnd)?.state.button_size())),
            TB_GETPADDING => {
                held(state.bars, hwnd)?;
                done(packed(PADDING))
            }
            TB_GETROWS | TB_GETTEXTROWS => {
                held(state.bars, hwnd)?;
                done(1)
            }
            TB_GETSTYLE => done(held(state.bars, hwnd)?.style),
            TB_GETEXTENDEDSTYLE => {
                held(state.bars, hwnd)?;
                done(0)
            }
            _ => Err(message()),
        }
    }

    fn resume(mut state: Bars<'_>, next: Next, reply: Told) -> Procedure {
        match (next, reply) {
            (Next::Defaulted, Told::Value(value)) | (Next::Answered(value), Told::Value(_) | Told::Done) => done(value),
            (Next::Versioned(hwnd, created), Told::Version6(version6)) => {
                let own = style(created).ok_or_else(|| refused(Comctl32Case::ToolbarStyle))?;
                ask(Request::Restyle { hwnd, own, created }, Next::Restyled(Creation { hwnd, version6, created }, own))
            }
            (Next::Restyled(creation, own), Told::Restyled(before)) => restyled(creation, own, before),
            (Next::Fonted(creation, parent, told_style), Told::Value(font)) => {
                let bar = Bar { state: Toolbar { version6: creation.version6, ..Toolbar::default() }, font, lent: false, style: told_style };
                state.bars.insert(creation.hwnd.0, bar);
                ask(Request::Call(Function::Send, vec![parent.0, NOTIFY_FORMAT, creation.hwnd.0, NOTIFY_QUERY]), Next::Notified(creation.hwnd))
            }
            (Next::Notified(hwnd), Told::Value(_)) => settling::settle(hwnd, Counted::Images, 0),
            (Next::Settling(hwnd, counted, answer), Told::Seen(seen)) => settling::tall(state.bars, hwnd, (counted, answer), seen),
            (Next::Placing(hwnd, answer, style, height), Told::Client(client)) => settling::placed(hwnd, (answer, style, height), client),
            (Next::Framing(pointer), Told::Seen(seen)) => buttons::calculated(&mut state.guest, pointer, seen),
            (Next::Dividing(hwnd), Told::Seen(seen)) => divider(hwnd, seen),
            (Next::Backing(dc), Told::Seen(seen)) => backed(dc, seen),
            (Next::Imaged(hwnd, list), Told::ImageSize(size)) => buttons::images(state.bars, hwnd, list, size),
            (Next::Locating(hwnd, index, out), Told::Seen(seen)) => buttons::item(&mut state, hwnd, (index, out), seen),
            (Next::Measured(adding, button), Told::Label(label)) => buttons::measured(&mut state, adding, button, label),
            (next, reply) => painting::step(&mut state, next, reply),
        }
    }
}

/// 様式を足した後: 親があれば書体を作る。
///
/// # 契約
/// - 拒む: 無いウィンドウか親の無い帯
/// - 後: 書体の問い @test(sake::guests toolbar::the_default_host_matches_windows)
fn restyled(creation: Creation, own: u32, before: Option<(Hwnd, u32)>) -> Procedure {
    let (parent, window) = before.ok_or_else(lacking)?;
    let told_style = told(Styles { window, own, created: creation.created });
    ask(Request::CreateFont, Next::Fonted(creation, parent, told_style))
}

/// WM_NCPAINT: CCS_NODIVIDER の無い帯は、非クライアントの上の 2 行に仕切り線を描く (guest/toolbarshow.golden)。
///
/// # 契約
/// - 拒む: 無いウィンドウ、大きすぎる幅
/// - 後: 仕切り線を描いて 0 @test(sake::guests toolbarshow::the_default_host_matches_windows) @test(sake::guests toolbarshow6::the_default_host_matches_windows)
fn divider(hwnd: Hwnd, seen: Option<Seen>) -> Procedure {
    let seen = seen.ok_or_else(lacking)?;
    if !divided(seen.style) {
        return done(0);
    }
    let width = i32::try_from(seen.window.size().0).map_err(|_| lacking())?;
    ask(Request::Divider(hwnd, notify::divider(width)), Next::Answered(0))
}

/// 版 6 の WM_ERASEBKGND: 平らでない帯はウィンドウの大きさを面の色で塗る。
///
/// # 契約
/// - 拒む: 無いウィンドウ、大きすぎる大きさ
/// - 後: TRUE @test(sake::guests toolbarshow6::the_default_host_matches_windows)
fn backed(dc: u32, seen: Option<Seen>) -> Procedure {
    let seen = seen.ok_or_else(lacking)?;
    if flat(seen.style) {
        return done(1);
    }
    let (width, height) = seen.window.size();
    let edge = |length| i32::try_from(length).map_err(|_| lacking());
    ask(Request::Face { dc, rect: [0, 0, edge(width)?, edge(height)?] }, Next::Answered(1))
}

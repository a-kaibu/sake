//! DefWindowProcA: 手続きが既定の処理へ渡したメッセージ。
//!
//! 枠の無いポップアップの既定の処理 (Windows 実機: guest/window.golden・guest/input.golden):
//! WM_NCHITTEST はウィンドウの中なら HTCLIENT、WM_SETCURSOR はクラスのカーソルが無ければ FALSE、
//! WM_NCACTIVATE は TRUE、WM_ACTIVATE は活性化ならフォーカスを移し、WM_IME_SETCONTEXT は
//! WM_IME_NOTIFY (得たら IMN_OPENSTATUSWINDOW、失ったら IMN_CLOSESTATUSWINDOW) を送り、
//! WM_RBUTTONUP は WM_CONTEXTMENU を送り、WM_PAINT は描き直しを済ませる。

use crate::guest::Va;
use crate::win::abi::{self, Guest};
use super::api::{WM_CLOSE, WM_CREATE, WM_DESTROY, WM_GETMINMAXINFO, WM_MOVE, WM_NCCALCSIZE, WM_NCCREATE, WM_NCDESTROY, WM_NULL, WM_SIZE, WM_UAHDESTROYWINDOW, WM_USER, begin_destroy, name};
use super::accel::{WM_COMMAND, WM_INITMENU, WM_INITMENUPOPUP, WM_UNINITMENUPOPUP};
use super::input::{WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, point_lparam};
use super::retrieve::{HTCLIENT, WM_NCHITTEST, WM_PAINT, WM_SETCURSOR};
use super::seq::{self, Check, Done, Effect, Param, SWP_NOCLIENTMOVE, SWP_NOCLIENTSIZE, Send, Step, WM_IME_SETCONTEXT, WM_KILLFOCUS, WM_SETFOCUS};
use super::{Hwnd, Point, WM_TIMER};
use crate::end::End;
use crate::win::api::{At, TRUE, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, access_violation, state};

/// WM_ERASEBKGND。
pub(super) const WM_ERASEBKGND: u32 = 0x0014;
/// WM_GETICON・WM_SETICON と ICON_SMALL・ICON_BIG・ICON_SMALL2。
pub(super) const WM_GETICON: u32 = 0x007F;
const WM_SETICON: u32 = 0x0080;
pub(super) const ICON_SMALL: u32 = 0;
pub(super) const ICON_BIG: u32 = 1;
pub(super) const ICON_SMALL2: u32 = 2;
/// WM_SHOWWINDOW。
const WM_SHOWWINDOW: u32 = 0x0018;
/// WM_NCPAINT。
const WM_NCPAINT: u32 = 0x0085;
/// WM_SETTEXT。
pub(super) const WM_SETTEXT: u32 = 0x000C;
/// WM_CAPTURECHANGED (マウスの捕まえを失ったウィンドウへ送る)。
const WM_CAPTURECHANGED: u32 = 0x0215;
/// WM_MOUSELEAVE (TrackMouseEvent の追跡が積む)。
const WM_MOUSELEAVE: u32 = 0x02A3;
/// WM_NCUAHDRAWCAPTION (見えるウィンドウの題名を替えた DefWindowProcA が送る)。
const WM_NCUAHDRAWCAPTION: u32 = 0x00AE;
/// DrawCaption の旗 DC_ACTIVE。
const DC_ACTIVE: u32 = 0x0001;
/// DrawCaption の旗 DC_TEXT。
const DC_TEXT: u32 = 0x0008;
/// WM_CONTEXTMENU。
const WM_CONTEXTMENU: u32 = 0x007B;
/// WM_IME_NOTIFY。
const WM_IME_NOTIFY: u32 = 0x0282;
/// IMN_CLOSESTATUSWINDOW・IMN_OPENSTATUSWINDOW。
const IMN_CLOSESTATUSWINDOW: u32 = 0x0001;
const IMN_OPENSTATUSWINDOW: u32 = 0x0002;
/// WM_KEYDOWN・WM_KEYUP・WM_CHAR。
const KEYS: [u32; 3] = [0x0100, 0x0101, 0x0102];
/// WM_MOUSEMOVE から WM_MBUTTONDBLCLK まで。
const MOUSE: core::ops::RangeInclusive<u32> = 0x0200..=0x0209;
/// WM_RBUTTONUP。
const WM_RBUTTONUP: u32 = 0x0205;
/// WM_MOUSEWHEEL。
const WM_MOUSEWHEEL: u32 = 0x020A;
/// MM_WOM_OPEN から MM_WOM_DONE (CALLBACK_WINDOW の音の通知。既定の処理は何もしない)。
const MM_WOM: core::ops::RangeInclusive<u32> = 0x03BB..=0x03BD;
/// HTNOWHERE。
const HTNOWHERE: u32 = 0;
/// SIZE_RESTORED。
pub(super) const SIZE_RESTORED: u32 = 0;
/// WM_STYLECHANGING・WM_STYLECHANGED。
const WM_STYLECHANGING: u32 = 0x007C;
const WM_STYLECHANGED: u32 = 0x007D;
/// WM_DWMNCRENDERINGCHANGED (枠つきのウィンドウを見せた後に届く)。
pub(super) const WM_DWMNCRENDERINGCHANGED: u32 = 0x031F;
/// WINDOWPOS の flags の位置 (7 番目の語)。
const WINDOWPOS_WORDS: usize = 7;

const API: &str = "DefWindowProcA";

/// lParam の点 (符号つき 16 ビットの組)。
///
/// # 契約
/// - 前: なし
/// - 後: lParam の下の 16 ビットを x、上の 16 ビットを y にした符号つきの点
fn point(lparam: u32) -> Point {
    let [x0, x1, y0, y1] = lparam.to_le_bytes();
    Point { x: i32::from(i16::from_le_bytes([x0, x1])), y: i32::from(i16::from_le_bytes([y0, y1])) }
}

/// 題名を `title` の文字列にする (NULL なら空)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 資源の番号の題名、256 バイトを超える題名なら `End`
/// - 後: ウィンドウの題名を替えて TRUE。読めなければ access violation
/// - 変える: env, win.user32
/// - 失敗: 変えうる env — 文字列を読むために借りる
fn set_title(win: &mut Windows, env: &mut Env<'_>, at: At, handle: Hwnd, title: u32) -> Result<Reply, End> {
    let text = if title == 0 {
        Vec::new()
    } else {
        match name(win, env, at, API, title)? {
            Ok(Ok(text)) => text,
            Ok(Err(_)) => return Err(unsupported(API, "資源の番号の題名")),
            Err(reply) => return Ok(reply),
        }
    };
    if let Some(window) = win.user32.windows.get_mut(&handle) {
        window.text = text;
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: `at` は呼んだスレッドと呼び出し元の番地 @caller
/// - 拒む: 扱わない形のメッセージ (位置の変わる WM_WINDOWPOSCHANGED、クラスのブラシやカーソル、資源の番号の題名、WM_USER より下の挙げていないメッセージなど) なら `Err(End)`
/// - 後: 無いウィンドウには 0。あればメッセージごとに DefWindowProcA の既定の処理 (題名を覚える、壊し始める、焦点を移す、消去と検証、当たり判定、WM_CONTEXTMENU を送る) をし、その答え。ゲストのメモリを読めなければ access violation を上げる
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 題名を読むためにゲストのメモリを借りた後や、手順を積む途中で止まる
pub(super) fn def_window_proc_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, message, wparam, lparam]: [u32; 4]) -> Result<Reply, End> {
    // 呼ばれた時点のウィンドウの値 (面の画素は複製しない)。
    let Some((atom, erase, frame, client_rect)) = win.user32.window(hwnd).map(|window| (window.atom, window.erase, window.window, window.client)) else {
        return Ok(Reply::Return(0));
    };
    let handle = Hwnd(hwnd);
    match message {
        WM_NCCREATE => {
            let fields = match abi::read_value::<[u32; 12]>(win.core.process, env, Va::new(lparam)).or_fault()? {
                Ok(fields) => fields,
                Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
            };
            let [_, _, _, _, _, _, _, _, _, title, _, _] = fields;
            set_title(win, env, at, handle, title)
        }
        // 題名の見える (見えて題名の枠を持つ) ウィンドウには WM_NCUAHDRAWCAPTION を送る (Windows 実機 guest/sdlwindow.golden)。
        WM_SETTEXT => {
            let reply = set_title(win, env, at, handle, lparam)?;
            let shown = win.user32.window(hwnd).is_some_and(|window| window.visible && window.style & super::frame::WS_CAPTION == super::frame::WS_CAPTION);
            // wparam は DrawCaption の旗: 題名の文字 (DC_TEXT) と、活性なら DC_ACTIVE (Windows 実機で 9)。
            let active = win.user32.desktop.active == Some(handle) && !win.user32.desktop.behind;
            let flags = DC_TEXT | if active { DC_ACTIVE } else { 0 };
            match reply {
                Reply::Return(TRUE) if shown => seq::run(win, env, at.thread, vec![Step::Send(Send::values(handle, WM_NCUAHDRAWCAPTION, flags, 0))], Done::Value(TRUE)),
                Reply::Return(value) => Ok(Reply::Return(value)),
                reply @ (Reply::Return64(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_)) => Ok(reply),
            }
        }
        WM_CLOSE => begin_destroy(win, env, at, hwnd, 0),
        // クライアントの大きさが変われば WM_SIZE を送る (Windows 実機 guest/sdlwindow.golden)。位置と大きさが共に
        // 変われば WM_MOVE (クライアントの左上の画面の座標) と WM_SIZE を送る (guest/setmenu.golden のメニューを
        // 付け外しした SetMenu)。
        WM_WINDOWPOSCHANGED => {
            let fields = match abi::read_value::<[u32; WINDOWPOS_WORDS]>(win.core.process, env, Va::new(lparam)).or_fault()? {
                Ok(fields) => fields,
                Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
            };
            let [_, _, _, _, _, _, flags] = fields;
            let (width, height) = client_rect.size();
            let size = Send::values(handle, WM_SIZE, SIZE_RESTORED, (height & 0xFFFF) << 16 | (width & 0xFFFF));
            let origin = Send::values(handle, WM_MOVE, 0, point_lparam(Point { x: client_rect.left, y: client_rect.top }));
            let steps = match (flags & SWP_NOCLIENTMOVE != 0, flags & SWP_NOCLIENTSIZE != 0) {
                (true, true) => return Ok(Reply::Return(0)),
                (true, false) => vec![Step::Send(size)],
                (false, false) => vec![Step::Send(origin), Step::Send(size)],
                (false, true) => return Err(unsupported(API, "クライアントの位置だけが変わった WM_WINDOWPOSCHANGED")),
            };
            seq::run(win, env, at.thread, steps, Done::Value(0))
        }
        WM_NCACTIVATE => nc_activate(win, env, at, handle, wparam),
        WM_NCPAINT if win.user32.window(hwnd).is_some_and(|window| window.menu.is_some() && window.visible) => nc_paint_menu(win, env, at, handle, wparam),
        super::menu::WM_UAHDRAWMENU | super::menu::WM_UAHDRAWMENUITEM => Ok(Reply::Return(0)),
        WM_ACTIVATE if wparam & 0xFFFF != 0 => {
            if win.user32.desktop.active != Some(handle) {
                return Err(unsupported(API, "活性でないウィンドウの活性化の WM_ACTIVATE"));
            }
            seq::run(win, env, at.thread, vec![Step::Focus(handle)], Done::Value(0))
        }
        WM_IME_SETCONTEXT => {
            let notify = if wparam != 0 { IMN_OPENSTATUSWINDOW } else { IMN_CLOSESTATUSWINDOW };
            seq::run(win, env, at.thread, vec![Step::Send(Send::values(handle, WM_IME_NOTIFY, notify, 0))], Done::Value(0))
        }
        // クラスのブラシがあればクライアントの全体を塗って 1、無ければ何もせず 0 (Windows 実機 guest/showframed.golden・gui.golden)。
        WM_ERASEBKGND => {
            let background = win.user32.classes.get(&atom).map_or(0, |class| class.background);
            if background == 0 {
                return Ok(Reply::Return(0));
            }
            let (width, height) = client_rect.size();
            crate::win::gdi32::erase_background(&mut crate::win::ctx::Ctx::new(win, env, at), wparam, background, width.cast_signed(), height.cast_signed())?;
            Ok(Reply::Return(TRUE))
        }
        // BeginPaint と EndPaint と同じ: 消去を求められていれば WM_ERASEBKGND を送り、更新の領域を空にする。
        WM_PAINT => {
            let mut steps = Vec::new();
            if erase {
                steps.push(Step::Send(Send { hwnd: handle, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(handle) }));
            }
            steps.push(Step::Effect(Effect::Validate(handle)));
            seq::run(win, env, at.thread, steps, Done::Value(0))
        }
        WM_NCHITTEST => {
            let pt = point(lparam);
            if client_rect.contains(pt) {
                return Ok(Reply::Return(HTCLIENT));
            }
            if frame.contains(pt) {
                return Err(unsupported(API, "枠の上の WM_NCHITTEST"));
            }
            Ok(Reply::Return(HTNOWHERE))
        }
        WM_NCCALCSIZE => nc_calc_size(win, env, at, handle, wparam, lparam),
        super::menu::WM_UAHINITMENU => Ok(Reply::Return(super::menu::INIT_RESULT)),
        super::menu::WM_UAHMEASUREMENUITEM => super::menu::measure_item(win, env, at, lparam),
        super::wintext::WM_GETTEXT => super::wintext::default_get_text(win, env, at, handle, wparam, lparam),
        super::wintext::WM_GETTEXTLENGTH => Ok(Reply::Return(super::wintext::default_text_length(win, handle))),
        WM_SETICON | WM_GETICON => icon_message(win, env, at, handle, message, [wparam, lparam]),
        WM_SETCURSOR => {
            let cursor = win.user32.classes.get(&atom).map_or(0, |class| class.cursor);
            if cursor != 0 {
                return Err(unsupported(API, "クラスのカーソルを使う WM_SETCURSOR"));
            }
            Ok(Reply::Return(0))
        }
        WM_RBUTTONUP => {
            let client = point(lparam);
            let screen = Point { x: client.x.wrapping_add(client_rect.left), y: client.y.wrapping_add(client_rect.top) };
            let send = Send::values(handle, WM_CONTEXTMENU, hwnd, point_lparam(screen));
            seq::run(win, env, at.thread, vec![Step::Send(send)], Done::Value(0))
        }
        // 枠の無いポップアップの WM_NCPAINT は描くものが無い。WM_GETMINMAXINFO は渡された値を変えない。メニューの知らせは何もしない (guest/translateaccel.golden)。
        WM_NULL | WM_CREATE | WM_DESTROY | WM_MOVE | WM_SIZE | WM_NCDESTROY | WM_GETMINMAXINFO | WM_UAHDESTROYWINDOW | WM_TIMER | WM_SHOWWINDOW
        | WM_WINDOWPOSCHANGING | WM_ACTIVATEAPP | WM_ACTIVATE | WM_SETFOCUS | WM_KILLFOCUS | WM_IME_NOTIFY | WM_NCPAINT | WM_CONTEXTMENU
        | WM_MOUSEWHEEL | WM_STYLECHANGING | WM_STYLECHANGED | WM_DWMNCRENDERINGCHANGED | WM_NCUAHDRAWCAPTION | WM_MOUSELEAVE | WM_CAPTURECHANGED | WM_COMMAND | WM_INITMENU | WM_INITMENUPOPUP | WM_UNINITMENUPOPUP => Ok(Reply::Return(0)),
        message if KEYS.contains(&message) || MOUSE.contains(&message) || MM_WOM.contains(&message) => Ok(Reply::Return(0)),
        message if message >= WM_USER => Ok(Reply::Return(0)),
        _ => Err(unsupported(API, "上に挙げていない WM_USER より下のメッセージ")),
    }
}

/// WM_NCACTIVATE の既定の処理: メニューの行のある見えるウィンドウは、wParam が 0 なら非活性の色で、他は活性の色で
/// メニューの行を描いて ([`super::menu::draw_steps`]) TRUE (Windows 実機 guest/showframed.golden)。他は何もせず TRUE。
///
/// # 契約
/// - 前: なし
/// - 拒む: メニューの行のある隠れたウィンドウ、[`super::menu::draw_steps`] の拒むものなら `End`
/// - 後: 上の答え @test(sake::showframed showframed::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 描く列を始める途中で止まる
fn nc_activate(win: &mut Windows, env: &mut Env<'_>, at: At, handle: Hwnd, wparam: u32) -> Result<Reply, End> {
    match win.user32.window(handle.0).map(|window| (window.menu.is_some(), window.visible)) {
        Some((true, true)) => {
            let steps = super::menu::draw_steps(win, handle, wparam == 0)?;
            seq::run(win, env, at.thread, steps, Done::Value(TRUE))
        }
        Some((true, false)) => Err(unsupported(API, "メニューの行のある隠れたウィンドウの WM_NCACTIVATE")),
        Some((false, _)) | None => Ok(Reply::Return(TRUE)),
    }
}

/// メニューの行のある見えるウィンドウの WM_NCPAINT の既定の処理: 全体 (wParam 1) を描くとき、活性のウィンドウなら活性の
/// 色でメニューの行を描いて 0 (Windows 実機 guest/showframed.golden。前面でない活性のウィンドウも活性の色)。
///
/// # 契約
/// - 前: `handle` はメニューの行のある見えるウィンドウ @caller
/// - 拒む: 一部の領域 (wParam が 1 でない)、活性でないウィンドウ、[`super::menu::draw_steps`] の拒むものなら `End`
/// - 後: 上の答え @test(sake::showframed showframed::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 描く列を始める途中で止まる
fn nc_paint_menu(win: &mut Windows, env: &mut Env<'_>, at: At, handle: Hwnd, wparam: u32) -> Result<Reply, End> {
    if wparam != 1 {
        return Err(unsupported(API, "メニューの行のあるウィンドウの一部の WM_NCPAINT"));
    }
    if win.user32.desktop.active != Some(handle) {
        return Err(unsupported(API, "メニューの行のある活性でないウィンドウの WM_NCPAINT"));
    }
    let steps = super::menu::draw_steps(win, handle, false)?;
    seq::run(win, env, at.thread, steps, Done::Value(0))
}

/// WM_SETICON・WM_GETICON の既定の処理。実機 (guest/delphiapp.golden): WM_SETICON は大きいアイコンを替えて前のアイコンを
/// 返し、前が無ければ 0 で最後のエラーを ERROR_INVALID_HANDLE にする。WM_GETICON は小さいアイコンを替えていなければ 0。
/// ICON_SMALL2 は大きいアイコンを替えていなければ、クラスのアイコンがあっても 0 (guest/menuicon.golden)。
///
/// # 契約
/// - 前: `message` は WM_SETICON か WM_GETICON @caller
/// - 拒む: ICON_BIG の他か NULL のアイコンの WM_SETICON、大きいアイコンを替えた後の ICON_SMALL2 と他の種類の WM_GETICON は `Unsupported`
/// - 後: 上の答え @test(the_delphiapp_scenario_translated_matches_windows) @test(sake::menuicon menuicon::the_default_host_matches_windows)
/// - 変える: env, win.user32
/// - 失敗: 変えうる env, win.user32 — アイコンを替えた後、最後のエラーを書く途中で止まる
fn icon_message(win: &mut Windows, env: &mut Env<'_>, at: At, handle: Hwnd, message: u32, [wparam, lparam]: [u32; 2]) -> Result<Reply, End> {
    if message == WM_GETICON {
        return match wparam {
            ICON_BIG => Ok(Reply::Return(win.user32.window(handle.0).map_or(0, |window| window.big_icon))),
            ICON_SMALL => Ok(Reply::Return(0)),
            // WM_SETICON で大きいアイコンを替えていなければ、クラスのアイコンがあっても 0 (Windows 実機 guest/menuicon.golden)。
            ICON_SMALL2 => match win.user32.window(handle.0).map_or(0, |window| window.big_icon) {
                0 => Ok(Reply::Return(0)),
                _ => Err(unsupported(API, "WM_SETICON で替えた大きいアイコンから作る ICON_SMALL2 の WM_GETICON")),
            },
            _ => Err(unsupported(API, "ICON_SMALL・ICON_BIG・ICON_SMALL2 の他の WM_GETICON")),
        };
    }
    if wparam != ICON_BIG || lparam == 0 {
        return Err(unsupported(API, "ICON_BIG の他か NULL のアイコンの WM_SETICON"));
    }
    let window = win.user32.windows.get_mut(&handle).ok_or(state("ウィンドウが無い"))?;
    match core::mem::replace(&mut window.big_icon, lparam) {
        0 => win.fail(env, at.thread, WinError::INVALID_HANDLE, 0),
        old => Ok(Reply::Return(old)),
    }
}

/// WM_NCCALCSIZE の既定の処理: `lparam` の (wParam が 1 なら NCCALCSIZE_PARAMS の最初の) 長方形
/// (ウィンドウの長方形) をクライアントの長方形に縮める。メニューつきのウィンドウは、メニューの行を計るメッセージを送って
/// 並べてから、メニューの行も除いて縮める ([`super::menu::calc_size`])。
///
/// # 契約
/// - 前: なし
/// - 拒む: wParam が 0 と 1 でないか、メニューつきのウィンドウの wParam 1 で今のウィンドウの長方形と違う長方形か、ウィンドウの様式の枠を測っていなければ `End`
/// - 後: 無いウィンドウには 0。題名の欄のあるウィンドウの wParam 0 は最後のエラーを 0 にする。メニューつきのウィンドウは計るメッセージの列を始める。他は長方形を枠の幅だけ縮め、枠がなくても逆転した辺を補正して書き、0。読み書きできなければ access violation @test(the_frame_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 最後のエラーを書いた後、書く途中か、計る DC を作った後で止まる
fn nc_calc_size(win: &mut Windows, env: &mut Env<'_>, at: At, hwnd: Hwnd, wparam: u32, lparam: u32) -> Result<Reply, End> {
    if wparam > 1 {
        return Err(unsupported(API, "wParam が 0 と 1 でない WM_NCCALCSIZE"));
    }
    let Some(window) = win.user32.window(hwnd.0) else { return Ok(Reply::Return(0)) };
    let insets = super::frame::window_insets(API, window)?;
    let menu = window.menu.as_ref().map(|menu| menu.handle);
    let current = window.window;
    // 題名の欄のあるウィンドウの wParam 0 の既定の処理は、初めに最後のエラーを 0 にする (Windows 実機 guest/createerr.golden の
    // second・menuicon.golden の w2〜w5: スレッドに他のウィンドウがあるときの作成)。
    if wparam == 0 && window.style & super::frame::WS_CAPTION == super::frame::WS_CAPTION {
        win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    }
    let [left, top, right, bottom] = match abi::read_value::<[u32; 4]>(win.core.process, env, Va::new(lparam)).or_fault()? {
        Ok(fields) => fields.map(u32::cast_signed),
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    let rect = super::Rect { left, top, right, bottom };
    if let Some(menu) = menu {
        // wParam 1 は、枠の変わった (SetMenu・DrawMenuBar の SWP_FRAMECHANGED) 今の長方形だけを測った
        // (guest/setmenu.golden)。
        if wparam != 0 && rect != current {
            return Err(unsupported(API, "メニューつきのウィンドウの移動と大きさの変更の WM_NCCALCSIZE"));
        }
        return super::menu::calc_size(win, env, at, hwnd, menu, lparam, rect);
    }
    super::frame::write_rect(win, env, at, lparam, insets.client(rect), 0)
}

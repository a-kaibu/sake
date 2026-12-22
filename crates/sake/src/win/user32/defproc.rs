//! DefWindowProcA・DefWindowProcW: 手続きが既定の処理へ渡したメッセージ。二つは題名の文字種だけが違う。
//!
//! 枠の無いポップアップの既定の処理 (Windows 実機: guest/window.golden・guest/input.golden):
//! WM_NCHITTEST はウィンドウの中なら HTCLIENT、WM_SETCURSOR はクラスのカーソル (題名の欄なら矢印) を今のカーソルにして FALSE、
//! WM_NCACTIVATE は TRUE、WM_ACTIVATE は活性化ならフォーカスを移し、WM_IME_SETCONTEXT は
//! WM_IME_NOTIFY (得たら IMN_OPENSTATUSWINDOW、失ったら IMN_CLOSESTATUSWINDOW) を送り、
//! WM_RBUTTONUP は WM_CONTEXTMENU を送り、WM_PAINT は描き直しを済ませる。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use super::clipboard::{WM_CHANGECBCHAIN, WM_CLIPBOARDUPDATE, WM_DESTROYCLIPBOARD, WM_DRAWCLIPBOARD, WM_RENDERALLFORMATS, WM_RENDERFORMAT};
use super::api::{WM_CLOSE, WM_CREATE, WM_DESTROY, WM_GETMINMAXINFO, WM_MOVE, WM_NCCALCSIZE, WM_NCCREATE, WM_NCDESTROY, WM_NULL, WM_SIZE, WM_UAHDESTROYWINDOW, WM_USER};
use super::destroy::begin_destroy;
use super::cursor::{Pointed, Shared};
use super::accel::{WM_COMMAND, WM_INITMENU, WM_INITMENUPOPUP, WM_UNINITMENUPOPUP};
use super::input::{WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, point_lparam};
use super::retrieve::{HTCLIENT, MA_ACTIVATE, WM_MOUSEACTIVATE, WM_NCHITTEST, WM_PAINT, WM_SETCURSOR};
use super::seq::{self, Check, Done, Effect, Param, SWP_NOCLIENTMOVE, SWP_NOCLIENTSIZE, Send, Step, WM_IME_NOTIFY, WM_IME_SETCONTEXT, WM_KILLFOCUS, WM_SETFOCUS};
use super::{Encoding, Hwnd, Point, Rect, WM_TIMER};
use crate::end::End;
use crate::run::CodePage;
use crate::win::api::{FALSE, TRUE, unsupported};
use crate::win::callback::{Arg, Then};
use crate::win::error::WinError;
use crate::win::{Reply, access_violation, state};

/// WM_CTLCOLORMSGBOX。
const WM_CTLCOLORMSGBOX: u32 = 0x0132;
/// WM_CTLCOLOREDIT。
pub(super) const WM_CTLCOLOREDIT: u32 = 0x0133;
/// WM_CTLCOLORLISTBOX。
const WM_CTLCOLORLISTBOX: u32 = 0x0134;
/// WM_CTLCOLORBTN。
pub(super) const WM_CTLCOLORBTN: u32 = 0x0135;
/// WM_CTLCOLORSTATIC。
pub(super) const WM_CTLCOLORSTATIC: u32 = 0x0138;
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
pub(super) const WM_NCPAINT: u32 = 0x0085;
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
/// WM_CHANGEUISTATE。
pub(super) const WM_CHANGEUISTATE: u32 = 0x0127;
/// UIS_INITIALIZE。
pub(super) const UIS_INITIALIZE: u32 = 3;
/// WM_CONTEXTMENU。
const WM_CONTEXTMENU: u32 = 0x007B;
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
/// 動画の再生の終わりか中断の知らせ (winmm の MCI_NOTIFY、guest/mcistop.golden)。
const MM_MCINOTIFY: u32 = 0x03B9;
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

/// lParam の点 (符号つき 16 ビットの組)。
///
/// # 契約
/// - 後: lParam の下の 16 ビットを x、上の 16 ビットを y にした符号つきの点
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> Point)]
fn point(lparam: u32) -> Point {
    let [x0, x1, y0, y1] = lparam.to_le_bytes();
    Point { x: i32::from(i16::from_le_bytes([x0, x1])), y: i32::from(i16::from_le_bytes([y0, y1])) }
}

/// 題名を `title` の文字列にする (NULL なら空)。
///
/// # 契約
/// - 拒む: [`super::wintext::read_title`] の拒む題名、資源の番号の題名なら `End`
/// - 後: ウィンドウの題名を替えて TRUE。読めなければ access violation @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列を読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Hwnd, u32) -> Result<Reply, End>)]
fn set_title(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, handle: Hwnd, title: u32) -> Result<Reply, End> {
    let text = match super::wintext::read_title(ctx, encoding, title)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if let Some(window) = ctx.dll_mut().windows.get_mut(&handle) {
        window.text = text;
    }
    Ok(Reply::Return(TRUE))
}

/// SWP_NOSIZE。
const SWP_NOSIZE: u32 = 0x0001;
/// WS_POPUP・WS_CHILD。
const WS_POPUP_OR_CHILD: u32 = 0xC000_0000;
/// WS_POPUP。
const WS_POPUP: u32 = 0x8000_0000;

/// WM_WINDOWPOSCHANGING の既定の処理が WM_GETMINMAXINFO を送るか: SWP_NOSIZE があれば送らず、無ければ重なるウィンドウ
/// (WS_POPUP も WS_CHILD も無い) には送り (guest/movewin.golden)、ポップアップ (WS_POPUP があり WS_CHILD が無い) には
/// 送らない (guest/swpmove.golden)。
///
/// # 契約
/// - 拒む: SWP_NOSIZE が無く、子のウィンドウ (Windows で測っていない) なら `Err(WindowPosSizeOtherStyle)` @kani(user_changing_sizes)
/// - 後: 上の答え @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests swpmove::the_default_host_matches_windows) @kani(user_changing_sizes)
///
/// 篩型で絞らない: 旗と様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Result<bool, User32Case>)]
pub(super) const fn changing_sizes(flags: u32, style: u32) -> Result<bool, User32Case> {
    if flags & SWP_NOSIZE != 0 {
        Ok(false)
    } else if style & WS_POPUP_OR_CHILD == 0 {
        Ok(true)
    } else if style & WS_POPUP_OR_CHILD == WS_POPUP {
        Ok(false)
    } else {
        Err(User32Case::WindowPosSizeOtherStyle)
    }
}

/// WINDOWPOS (`lparam`) の旗を読む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 読めれば旗、読めなければ access violation を上げる答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むためにゲストのメモリを借りた後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32) -> Result<Result<u32, Reply>, End>)]
fn window_pos_flags(ctx: &mut Ctx<'_, '_, User>, lparam: u32) -> Result<Result<u32, Reply>, End> {
    let at = ctx.at();
    Ok(match abi::read_value::<[u32; WINDOWPOS_WORDS]>(ctx.core().process, ctx.env(), Va::new(lparam)).or_fault()? {
        Ok([_, _, _, _, _, _, flags]) => Ok(flags),
        Err(fault) => Err(Reply::Raise(access_violation(at.eip, fault))),
    })
}

/// DefWindowProcA(WM_SETCURSOR): 子なら先に親へ同じメッセージを送り、[`super::cursor::pointed`] のカーソルを今のカーソルにする。
///
/// # 契約
/// - 拒む: [`super::cursor::pointed`] の拒む場所、親の手続きが 0 でない答えを返す (Windows で測っていない) なら `End`
/// - 後: 子なら親へ同じ引数の WM_SETCURSOR を送ってから、選んだカーソルを呼んだスレッドの今のカーソルにし、大きさを変える枠なら TRUE、他は 0。最後のエラーは変えない @test(sake::guests classcursor::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
/// - 順序: 親の手続きが戻ってから今のカーソルを替える
///
/// 篩型で絞らない: 引数はどの値でも (比べて渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, u16, [u32; 2]) -> Result<Reply, End>)]
fn set_cursor(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, atom: u16, [wparam, lparam]: [u32; 2]) -> Result<Reply, End> {
    let thread = ctx.thread();
    let class = ctx.dll().local.classes.get(&atom).map_or(0, |class| class.cursor);
    let pointed = super::cursor::pointed(class, lparam & 0xFFFF, lparam >> 16).ok_or(unsupported(api, User32Case::ClassCursorSetCursor))?;
    let mut steps = Vec::new();
    if let Some(super::Family::Child { parent, .. }) = ctx.dll().window(handle.0).map(|window| window.family) {
        steps.push(Step::Send(Send { hwnd: parent, message: WM_SETCURSOR, wparam: Param::Value(wparam), lparam: Param::Value(lparam), check: Check::Equals(0) }));
    }
    let shared = |cursor| super::icons::shared_cursor(cursor).ok_or(state("共有のカーソルのハンドルが無い"));
    let (cursor, answer) = match pointed {
        Pointed::Class(cursor) => (Some(cursor), FALSE),
        Pointed::Arrow => (Some(shared(Shared::Arrow)?), FALSE),
        Pointed::Sizing(cursor) => (Some(shared(cursor)?), TRUE),
        Pointed::Keep => (None, FALSE),
    };
    if let Some(cursor) = cursor {
        steps.push(Step::Effect(Effect::Point { thread, cursor }));
    }
    if steps.is_empty() {
        return Ok(Reply::Return(answer));
    }
    seq::run(ctx, thread, steps, Done::Value(answer))
}

/// DefWindowProcA(WM_WINDOWPOSCHANGING): [`changing_sizes`] が送ると言えば WM_GETMINMAXINFO を送り、答えの範囲に移す先の
/// 長方形を収める。
///
/// # 契約
/// - 拒む: [`changing_sizes`] の拒む形、kome の失敗なら `End`
/// - 後: 送らなければ 0。送るなら WM_GETMINMAXINFO の列を始めて 0。WINDOWPOS を読めなければ access violation を上げる @test(sake::guests movewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, u32) -> Result<Reply, End>)]
fn window_pos_changing(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, lparam: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let flags = match window_pos_flags(ctx, lparam)? {
        Ok(flags) => flags,
        Err(raise) => return Ok(raise),
    };
    let style = ctx.dll().window(handle.0).map_or(0, |window| window.style);
    if !changing_sizes(flags, style).map_err(|case| unsupported(api, case))? {
        return Ok(Reply::Return(0));
    }
    seq::run(ctx, at.thread, vec![Step::Send(Send { hwnd: handle, message: WM_GETMINMAXINFO, wparam: Param::Value(0), lparam: Param::MinMax(handle), check: Check::Track(handle) })], Done::Value(0))
}

/// WM_NCCREATE の既定の処理: CREATESTRUCTA (`lparam`) の題名を覚える。
///
/// # 契約
/// - 拒む: [`set_title`] の拒むものなら `End`
/// - 後: 題名を覚えて TRUE。CREATESTRUCTA を読めなければ access violation を上げる @test(sake::guests window::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 題名を読むためにゲストのメモリを借りた後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Hwnd, u32) -> Result<Reply, End>)]
fn create_title(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, handle: Hwnd, lparam: u32) -> Result<Reply, End> {
    let fields = match ctx.read_or_raise::<[u32; 12]>(Va::new(lparam))? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    let [_, _, _, _, _, _, _, _, _, title, _, _] = fields;
    set_title(ctx, encoding, handle, title)
}

/// WM_SETTEXT の既定の処理。
///
/// 題名の見える (見えて題名の枠を持つ) ウィンドウには WM_NCUAHDRAWCAPTION を送る (Windows 実機 guest/sdlwindow.golden)。
///
/// # 契約
/// - 拒む: [`set_title`] の拒むものなら `End`
/// - 後: 題名を覚えて TRUE。題名の見えるウィンドウには WM_NCUAHDRAWCAPTION を送ってから TRUE @test(sake::guests sdlwindow::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 題名を覚えた後で送れずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Hwnd, u32) -> Result<Reply, End>)]
fn set_text(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, handle: Hwnd, lparam: u32) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let reply = set_title(ctx, encoding, handle, lparam)?;
    let shown = ctx.dll().window(handle.0).is_some_and(|window| window.visible && window.style & super::frame::WS_CAPTION == super::frame::WS_CAPTION);
    // wparam は DrawCaption の旗: 題名の文字 (DC_TEXT) と、活性なら DC_ACTIVE (Windows 実機で 9)。
    let active = ctx.dll().desktop.activation.active() == Some(handle) && !ctx.dll().desktop.activation.behind();
    let flags = DC_TEXT | if active { DC_ACTIVE } else { 0 };
    match reply {
        Reply::Return(TRUE) if shown => seq::run(ctx, thread, vec![Step::Send(Send::values(handle, WM_NCUAHDRAWCAPTION, flags, 0))], Done::Value(TRUE)),
        Reply::Return(value) => Ok(Reply::Return(value)),
        reply @ (Reply::Return64(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_)) => Ok(reply),
    }
}

/// WM_WINDOWPOSCHANGED の既定の処理。
///
/// クライアントの大きさが変われば WM_SIZE を送る (Windows 実機 guest/sdlwindow.golden)。位置と大きさが共に
/// 変われば WM_MOVE (クライアントの左上の画面の座標) と WM_SIZE を送る (guest/setmenu.golden のメニューを
/// 付け外しした SetMenu)。位置だけなら WM_MOVE だけ (guest/swpmenu.golden)。
///
/// # 契約
/// - 拒む: 送る列を始められなければ `End`
/// - 後: 上のメッセージを送って 0。WINDOWPOS を読めなければ access violation を上げる @test(sake::guests sdlwindow::the_default_host_matches_windows) @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests swpmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番地と長方形はどの値でも (読んで渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, Rect) -> Result<Reply, End>)]
fn window_pos_changed(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, lparam: u32, client_rect: Rect) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let flags = match window_pos_flags(ctx, lparam)? {
        Ok(flags) => flags,
        Err(raise) => return Ok(raise),
    };
    let (width, height) = client_rect.size();
    let size = Send::values(handle, WM_SIZE, SIZE_RESTORED, (height & 0xFFFF) << 16 | (width & 0xFFFF));
    let origin = Send::values(handle, WM_MOVE, 0, point_lparam(Point { x: client_rect.left, y: client_rect.top }));
    let steps = match (flags & SWP_NOCLIENTMOVE != 0, flags & SWP_NOCLIENTSIZE != 0) {
        (true, true) => return Ok(Reply::Return(0)),
        (true, false) => vec![Step::Send(size)],
        (false, false) => vec![Step::Send(origin), Step::Send(size)],
        (false, true) => vec![Step::Send(origin)],
    };
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// # 契約
/// - 拒む: [`def_window_proc`] の拒むもの
/// - 後: [`def_window_proc`] の A 版 @test(sake::guests wintext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`def_window_proc`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn def_window_proc_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    def_window_proc(ctx, Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`def_window_proc`] の拒むもの
/// - 後: [`def_window_proc`] の W 版 @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`def_window_proc`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn def_window_proc_w(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    def_window_proc(ctx, Encoding::Wide, args)
}

/// # 契約
/// - 前: `at` は呼んだスレッドと呼び出し元の番地 @caller
/// - 拒む: ウィンドウと文字種の違う文字のメッセージ、扱わない形のメッセージ (位置の変わる WM_WINDOWPOSCHANGED、クラスのブラシやカーソル、資源の番号の題名、WM_USER より下の挙げていないメッセージなど) なら `Err(End)`
/// - 後: 無いウィンドウには 0。あればメッセージごとに 文字種 `encoding` の既定の処理 (題名を覚える、壊し始める、焦点を移す、消去と検証、当たり判定、WM_CONTEXTMENU を送る) をし、その答え。ゲストのメモリを読めなければ access violation を上げる
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 題名を読むためにゲストのメモリを借りた後や、手順を積む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn def_window_proc(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (hwnd, message, wparam, lparam): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    let api = encoding.def_proc();
    super::wintext::same_encoding(ctx, api, encoding, Hwnd(hwnd), message)?;
    // 呼ばれた時点のウィンドウの値 (面の画素は複製しない)。
    let Some((atom, erase, unframed, frame, client_rect)) = ctx.dll().window(hwnd).map(|window| (window.atom, window.erase, window.border == super::Border::Unpainted, window.window, window.client)) else {
        return Ok(Reply::Return(0));
    };
    let handle = Hwnd(hwnd);
    match message {
        WM_NCCREATE => create_title(ctx, encoding, handle, lparam),
        WM_SETTEXT => set_text(ctx, encoding, handle, lparam),
        WM_CLOSE => begin_destroy(ctx, hwnd, 0),
        WM_WINDOWPOSCHANGED => window_pos_changed(ctx, handle, lparam, client_rect),
        // 大きさの変わりうる (SWP_NOSIZE の無い) 重なるウィンドウには WM_GETMINMAXINFO を送り、答えの範囲に移す先の
        // 長方形を収める (Windows 実機 guest/movewin.golden: WM_WINDOWPOSCHANGING の中で送る)。
        WM_WINDOWPOSCHANGING => window_pos_changing(ctx, api, handle, lparam),
        WM_NCACTIVATE => nc_activate(ctx, handle, wparam),
        WM_NCPAINT if ctx.dll().window(hwnd).is_some_and(|window| window.menu.is_some() && window.visible) => nc_paint_menu(ctx, api, handle, wparam),
        WM_ACTIVATE if wparam & 0xFFFF != 0 => {
            if ctx.dll().desktop.activation.active() != Some(handle) {
                return Err(unsupported(api, User32Case::ActivateInactiveWindow));
            }
            seq::run(ctx, at.thread, vec![Step::FocusActivated(handle)], Done::Value(0))
        }
        super::across::WM_SYNCPAINT => super::across::sync_paint(ctx, handle, wparam),
        WM_IME_SETCONTEXT => ime_set_context(ctx, handle, wparam),
        WM_CTLCOLORMSGBOX | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN | super::dialog::own_class::WM_CTLCOLORDLG | WM_CTLCOLORSTATIC => {
            super::dialog::own_class::color_brush(ctx, message, wparam).map(Reply::Return).ok_or(unsupported(api, User32Case::OtherLowMessage))
        }
        WM_ERASEBKGND => erase_client(ctx, atom, wparam, client_rect.size()),
        // BeginPaint と EndPaint と同じ: 枠を描いていない子なら WM_NCPAINT を、消去を求められていれば WM_ERASEBKGND を送り、更新の領域を空にする。
        WM_PAINT => {
            let mut steps = Vec::new();
            if unframed {
                steps.extend([Step::Effect(Effect::Framed(handle)), super::child::frame_step(handle)]);
            }
            if erase {
                steps.push(Step::Send(Send { hwnd: handle, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(handle) }));
            }
            steps.push(Step::Effect(Effect::Validate(handle)));
            seq::run(ctx, at.thread, steps, Done::Value(0))
        }
        WM_NCHITTEST => {
            let pt = point(lparam);
            if client_rect.contains(pt.x, pt.y) {
                return Ok(Reply::Return(HTCLIENT));
            }
            if frame.contains(pt.x, pt.y) {
                return Err(unsupported(api, User32Case::NcHitTestOnFrame));
            }
            Ok(Reply::Return(HTNOWHERE))
        }
        // 何も送らない (Windows 実機 guest/dialog.golden・dxmenu.golden)。
        WM_CHANGEUISTATE if wparam == UIS_INITIALIZE && lparam == 0 => Ok(Reply::Return(0)),
        WM_CHANGEUISTATE => Err(unsupported(api, User32Case::UnmeasuredUiState)),
        WM_NCCALCSIZE => nc_calc_size(ctx, api, handle, [wparam, lparam]),
        WM_STYLECHANGED => super::caption::style_changed(ctx, api, handle, [wparam, lparam]),
        super::menu::WM_UAHINITMENU => super::menu::init::init_menu(ctx, handle, lparam),
        super::menu::WM_UAHMEASUREMENUITEM => super::menu::measure_item(ctx, lparam),
        super::wintext::WM_GETTEXT => super::wintext::default_get_text(ctx, encoding, handle, wparam, lparam),
        super::wintext::WM_GETTEXTLENGTH => super::wintext::default_text_length(ctx, encoding, handle).map(Reply::Return),
        WM_SETICON | WM_GETICON => icon_message(ctx, api, handle, message, [wparam, lparam]),
        // 子はまず親に問う。親の答えが既定の処理の答え (Windows 実機 guest/dxclick.golden: ダイアログにボタンの WM_MOUSEACTIVATE が届く)。
        WM_MOUSEACTIVATE if let Some(parent) = ctx.dll().parent_of(handle) => super::api::send(ctx, parent, message, Arg::Value(wparam), Arg::Value(lparam), Then::Result),
        WM_MOUSEACTIVATE if lparam & 0xFFFF == HTCLIENT => Ok(Reply::Return(MA_ACTIVATE)),
        WM_MOUSEACTIVATE => Err(unsupported(api, User32Case::MouseActivateOffClient)),
        WM_SETCURSOR => set_cursor(ctx, api, handle, atom, [wparam, lparam]),
        WM_RBUTTONUP => {
            let client = point(lparam);
            let screen = Point { x: client.x.wrapping_add(client_rect.left), y: client.y.wrapping_add(client_rect.top) };
            seq::run(ctx, at.thread, vec![Step::Send(Send::values(handle, WM_CONTEXTMENU, hwnd, point_lparam(screen)))], Done::Value(0))
        }
        super::family::WM_CANCELMODE if ctx.dll().desktop.capture.is_some() => Err(unsupported(api, User32Case::CancelModeWithCapture)),
        // 枠の無いポップアップの WM_NCPAINT は描くものが無い。WM_GETMINMAXINFO は渡された値を変えない。メニューの知らせは何もしない (guest/translateaccel.golden)。
        WM_NULL | WM_CREATE | WM_DESTROY | WM_MOVE | WM_SIZE | WM_NCDESTROY | WM_GETMINMAXINFO | WM_UAHDESTROYWINDOW | WM_TIMER | WM_SHOWWINDOW
        | WM_ACTIVATEAPP | WM_ACTIVATE | WM_SETFOCUS | WM_KILLFOCUS | WM_IME_NOTIFY | WM_NCPAINT | WM_CONTEXTMENU
        | super::child::WM_PARENTNOTIFY | WM_MOUSEWHEEL | WM_STYLECHANGING | super::display::switch::WM_DISPLAYCHANGE | WM_DWMNCRENDERINGCHANGED | WM_NCUAHDRAWCAPTION | WM_MOUSELEAVE | WM_CAPTURECHANGED | WM_COMMAND | WM_INITMENU | WM_INITMENUPOPUP | WM_UNINITMENUPOPUP
        | super::family::WM_CANCELMODE | super::family::WM_ENABLE | super::menu::WM_UAHDRAWMENU | WM_RENDERFORMAT | WM_RENDERALLFORMATS | WM_DESTROYCLIPBOARD | WM_DRAWCLIPBOARD | WM_CHANGECBCHAIN | WM_CLIPBOARDUPDATE => Ok(Reply::Return(0)),
        super::menu::WM_UAHDRAWMENUITEM => menu_item_drawn(ctx),
        message if KEYS.contains(&message) || MOUSE.contains(&message) || MM_WOM.contains(&message) || message == MM_MCINOTIFY => Ok(Reply::Return(0)),
        message if message >= WM_USER => Ok(Reply::Return(0)),
        _ => Err(unsupported(api, User32Case::OtherLowMessage)),
    }
}

/// WM_ERASEBKGND の既定の処理: クラス `atom` のブラシがあれば DC `dc` でクライアントの全体 (幅と高さ) を塗って 1、無ければ何もせず 0
/// (Windows 実機 guest/showframed.golden・gui.golden)。システムの色の番号 + 1 のブラシはその色で塗る (guest/othershow.golden の pixel.inside)。
///
/// # 契約
/// - 拒む: 塗れないブラシか DC なら `End`
/// - 後: 上の答え @test(sake::guests showframed::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塗る途中で止まる
///
/// 篩型で絞らない: 番号と大きさはどの値でも (表を引いて塗るだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u16, u32, (u32, u32)) -> Result<Reply, End>)]
fn erase_client(ctx: &mut Ctx<'_, '_, User>, atom: u16, dc: u32, (width, height): (u32, u32)) -> Result<Reply, End> {
    let background = ctx.dll().local.classes.get(&atom).map_or(0, |class| class.background);
    if background == 0 {
        return Ok(Reply::Return(0));
    }
    let brush = super::syscolor::class_brush(background);
    super::needs::erase_background(ctx, dc, brush, width.cast_signed(), height.cast_signed())?;
    Ok(Reply::Return(TRUE))
}

/// メニューの行の項目を描く WM_UAHDRAWMENUITEM の既定の処理: 最後のエラーを 0 にして 0 (Windows 実機 guest/fullwin.golden の widen)。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 最後のエラーは 0、答えは 0 @test(sake::guests fullwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn menu_item_drawn(ctx: &mut Ctx<'_, '_, User>) -> Result<Reply, End> {
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(0))
}

/// WM_IME_SETCONTEXT の既定の処理: WM_IME_NOTIFY (得たら IMN_OPENSTATUSWINDOW、失ったら IMN_CLOSESTATUSWINDOW) を送って 0
/// (Windows 実機 guest/input.golden)。ImmAssociateContext で入力文脈を外したウィンドウには送らずに 0
/// (guest/showpopcap.golden)。隠れたまま入力文脈を得たウィンドウにも送らず、その後で失っても送らない (guest/dxutwin.golden)。932 の Windows
/// (808、guest/imestatus.ja-golden) は送らずに 0。
///
/// # 契約
/// - 拒む: 列を始められなければ `End`
/// - 後: 上の答え @test(sake::guests imestatus_matches_japanese_windows) @test(sake::guests showpopcap::the_default_host_matches_windows) @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests input::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
fn ime_set_context(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, wparam: u32) -> Result<Reply, End> {
    let at = ctx.at();
    match ctx.core().code_page {
        CodePage::Japanese => return Ok(Reply::Return(0)),
        CodePage::Western => {}
    }
    if super::needs::ime_detached(ctx, handle) {
        return Ok(Reply::Return(0));
    }
    let window = ctx.dll().window(handle.0).ok_or(crate::win::state("WM_IME_SETCONTEXT のウィンドウが無い"))?;
    if !window.ime_status_open {
        return Ok(Reply::Return(0));
    }
    let notify = if wparam != 0 { IMN_OPENSTATUSWINDOW } else { IMN_CLOSESTATUSWINDOW };
    seq::run(ctx, at.thread, vec![Step::Send(Send::values(handle, WM_IME_NOTIFY, notify, 0))], Done::Value(0))
}

/// WM_NCACTIVATE の既定の処理: メニューの行のあるウィンドウは、wParam が 0 なら非活性の色で、他は活性の色で
/// メニューの行を描いて ([`super::menu::draw_steps`]) TRUE (Windows 実機 guest/showframed.golden)。メニューの行の無い
/// 題名の欄のあるウィンドウは、見えるかどうかによらず、ウィンドウで最初の WM_NCACTIVATE だけが WM_GETICON を
/// ICON_SMALL2・ICON_SMALL・ICON_BIG の順に送って TRUE (wParam に依らない)、二度目からは何も送らずに TRUE
/// (guest/ncactcap.golden・showpopcap.golden・showpoparea.golden。起こされた子のプロセスでも同じ: guest/fgchain.golden)。プロセスで最初に尋ねるときは最後のエラーを 0 にする。システムメニュー (WS_SYSMENU) の無い題名の欄はアイコンを描かないので尋ねない (guest/bootdlg.golden)。道具のウィンドウ ([`super::frame::tool_window`]) は尋ねない (guest/ownedtool.golden)。他は何もせず TRUE。
///
/// # 契約
/// - 拒む: [`super::menu::draw_steps`] の拒むものなら `End`
/// - 後: 上の答え @test(sake::guests showframed::the_default_host_matches_windows) @test(sake::guests ncactcap::the_default_host_matches_windows) @test(sake::guests showpopcap::the_default_host_matches_windows) @test(sake::guests showpoparea::the_default_host_matches_windows) @test(sake::guests fgchain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 尋ねた印を付けた後で列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
fn nc_activate(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, wparam: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let captioned = |style: u32| style & super::frame::WS_CAPTION == super::frame::WS_CAPTION;
    let icons = ctx.dll().window(handle.0).is_some_and(|window| window.style & super::frame::WS_SYSMENU != 0);
    if ctx.dll().window(handle.0).is_some_and(|window| window.menu.is_none() && super::frame::tool_window(window.style, window.ex_style)) {
        return Ok(Reply::Return(TRUE));
    }
    match ctx.dll().window(handle.0).map(|window| (window.menu.is_some(), captioned(window.style), window.caption_icons_asked)) {
        // 題名の欄のアイコンをまだ尋ねていなければ、隠れていても見せるところでも、初めの WM_UAHINITMENU の後に尋ねる
        // (guest/swpmenu.golden・guest/fullwin.golden の show)。
        Some((true, _, asked)) => {
            let mut steps = super::menu::draw_steps(ctx, handle, wparam == 0)?;
            if !asked {
                let icons = super::caption::ask_icons(ctx.dll_mut(), handle);
                steps.splice(1..1, icons);
            }
            seq::run(ctx, at.thread, steps, Done::Value(TRUE))
        }
        Some((false, true, false)) => {
            if !icons {
                return Ok(Reply::Return(TRUE));
            }
            let steps = super::caption::ask_icons(ctx.dll_mut(), handle);
            seq::run(ctx, at.thread, steps, Done::Value(TRUE))
        }
        Some((false, _, _)) | None => Ok(Reply::Return(TRUE)),
    }
}

/// メニューの行のある見えるウィンドウの WM_NCPAINT の既定の処理: 全体 (wParam 1) を描くときも領域を描くとき (メニューの行が
/// 領域の外でも。guest/fullwin.golden の widen) も、活性のウィンドウなら活性の色でメニューの行を描いて 0 (Windows 実機
/// guest/showframed.golden。前面でない活性のウィンドウも活性の色)。
///
/// # 契約
/// - 前: `handle` はメニューの行のある見えるウィンドウ @caller
/// - 拒む: wParam が 1 でも領域のハンドルでもない、活性でないウィンドウ、[`super::menu::draw_steps`] の拒むものなら `End`
/// - 後: 上の答え @test(sake::guests showframed::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, u32) -> Result<Reply, End>)]
fn nc_paint_menu(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, wparam: u32) -> Result<Reply, End> {
    let at = ctx.at();
    if wparam != 1 && !super::needs::is_region(ctx, wparam) {
        return Err(unsupported(api, User32Case::PartialNcPaintWithMenu));
    }
    if ctx.dll().desktop.activation.active() != Some(handle) {
        return Err(unsupported(api, User32Case::NcPaintInactiveWithMenu));
    }
    let steps = super::menu::draw_steps(ctx, handle, false)?;
    seq::run(ctx, at.thread, steps, Done::Value(0))
}

/// WM_SETICON・WM_GETICON の既定の処理。実機 (guest/delphiapp.golden): WM_SETICON は大きいアイコンを替えて前のアイコンを
/// 返し、前が無ければ 0 で最後のエラーを ERROR_INVALID_HANDLE にする。WM_GETICON は小さいアイコンを替えていなければ 0。
/// ICON_SMALL2 は大きいアイコンを替えていなければ、クラスのアイコンがあっても 0 (guest/menuicon.golden)。
///
/// # 契約
/// - 前: `message` は WM_SETICON か WM_GETICON @caller
/// - 拒む: ICON_BIG の他か NULL のアイコンの WM_SETICON、大きいアイコンを替えた後の ICON_SMALL2 と他の種類の WM_GETICON は `Unsupported`
/// - 後: 上の答え @test(the_delphiapp_scenario_translated_matches_windows) @test(sake::guests menuicon::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — アイコンを替えた後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, u32, [u32; 2]) -> Result<Reply, End>)]
fn icon_message(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, message: u32, [wparam, lparam]: [u32; 2]) -> Result<Reply, End> {
    if message == WM_GETICON {
        return match wparam {
            ICON_BIG => Ok(Reply::Return(ctx.dll().window(handle.0).map_or(0, |window| window.big_icon))),
            ICON_SMALL => Ok(Reply::Return(0)),
            // WM_SETICON で大きいアイコンを替えていなければ、クラスのアイコンがあっても 0 (Windows 実機 guest/menuicon.golden)。
            ICON_SMALL2 => match ctx.dll().window(handle.0).map_or(0, |window| window.big_icon) {
                0 => Ok(Reply::Return(0)),
                _ => Err(unsupported(api, User32Case::SmallIconFromSetBigIcon)),
            },
            _ => Err(unsupported(api, User32Case::OtherGetIcon)),
        };
    }
    if wparam != ICON_BIG || lparam == 0 {
        return Err(unsupported(api, User32Case::OtherSetIcon));
    }
    let window = ctx.dll_mut().windows.get_mut(&handle).ok_or(state("ウィンドウが無い"))?;
    match core::mem::replace(&mut window.big_icon, lparam) {
        0 => ctx.fail(WinError::INVALID_HANDLE, 0),
        old => Ok(Reply::Return(old)),
    }
}

/// WM_NCCALCSIZE の既定の処理: `lparam` の (wParam が 1 なら NCCALCSIZE_PARAMS の最初の) 長方形
/// (ウィンドウの長方形) をクライアントの長方形に縮める。メニューつきのウィンドウは、メニューの行を計るメッセージを送って
/// 並べてから、メニューの行も除いて縮める ([`super::menu::calc_size`])。
///
/// # 契約
/// - 拒む: wParam が 0 と 1 でないか、題名の欄が無くポップアップでもないメニューつきのウィンドウの wParam 1 で今のウィンドウの長方形と違う長方形か、ウィンドウの様式の枠を測っていなければ `End`
/// - 後: 無いウィンドウには 0。題名の欄のあるウィンドウの wParam 0 は最後のエラーを 0 にする。メニューつきのウィンドウは計るメッセージの列を始める。他は長方形を枠の幅だけ縮め、枠がなくても逆転した辺を補正して書き、0。読み書きできなければ access violation @test(the_frame_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書いた後、書く途中か、計る DC を作った後で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, [u32; 2]) -> Result<Reply, End>)]
fn nc_calc_size(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, [wparam, lparam]: [u32; 2]) -> Result<Reply, End> {
    if wparam > 1 {
        return Err(unsupported(api, User32Case::NcCalcSizeOtherWparam));
    }
    let Some(window) = ctx.dll().window(hwnd.0) else { return Ok(Reply::Return(0)) };
    // 項目の無いメニューのウィンドウには、メニューの行が無い (Windows 実機 guest/vclform.golden の nccreate.setmenu.empty)。
    // ゲストのクラスの子のウィンドウの枠は、作る間の wParam 0 だけを測った (guest/childwin.golden・ownedtool.golden)。
    let insets = if wparam == 0 && matches!(window.family, super::Family::Child { .. }) {
        super::child::insets(window.style, window.ex_style).map_err(|case| unsupported(api, case))?
    } else {
        super::frame::window_insets(api, window)?
    };
    let menu = window.menu.as_ref().filter(|_| super::menu::init::has_row(ctx.dll(), window)).map(|menu| menu.handle);
    let current = window.window;
    let captioned = super::frame::captioned(window.style);
    let popup = window.style & super::frame::WS_POPUP != 0;
    // 題名の欄のあるウィンドウの wParam 0 の既定の処理は、初めに最後のエラーを 0 にする (Windows 実機 guest/createerr.golden の
    // second・menuicon.golden の w2〜w5: スレッドに他のウィンドウがあるときの作成)。
    // その前に WM_NCCREATE の中の SetMenu が枠を変えていれば変えない (guest/vclform.golden)。
    let first = ctx.dll_mut().windows.get_mut(&hwnd).is_some_and(|window| window.border.prepare());
    if first && wparam == 0 && captioned {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    let rect = match ctx.read_or_raise::<super::Rect>(Va::new(lparam))? {
        Ok(rect) => rect,
        Err(reply) => return Ok(reply),
    };
    if let Some(menu) = menu {
        // wParam 1 は、枠の変わった (SetMenu・DrawMenuBar の SWP_FRAMECHANGED) 今の長方形 (guest/setmenu.golden) と、題名の欄の
        // あるウィンドウの新しい長方形 (guest/swpmenu.golden・formmenu.golden) と、題名の欄の無いポップアップの新しい長方形
        // (guest/fullpop.golden) だけを測った。
        if wparam != 0 && rect != current && !captioned && !popup {
            return Err(unsupported(api, User32Case::NcCalcSizeMenuWindow));
        }
        return super::menu::calc_size(ctx, hwnd, menu, lparam, rect);
    }
    let at = ctx.at();
    super::frame::write_rect(ctx, at, lparam, insets.client(rect), 0)
}

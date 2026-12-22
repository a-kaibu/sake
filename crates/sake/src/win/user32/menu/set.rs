//! ウィンドウのメニューを替える関数: SetMenu・DrawMenuBar (NScripter はメニューつきで作ったウィンドウの WM_CREATE で
//! 項目の印を変えた後に SetMenu(ウィンドウ, 同じメニュー) を呼ぶ)。
//!
//! Windows 実機 (guest/setmenu.golden・setmenuerr.golden・menuicon.golden・killmenu.golden、隠れた NScripter の様式のウィンドウ) で測った規則:
//! - どちらも枠を変える SetWindowPos (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED) と同じに、
//!   WM_WINDOWPOSCHANGING (位置と大きさは 0)、WM_NCCALCSIZE (wParam 1、今のウィンドウの長方形)、WM_WINDOWPOSCHANGED
//!   (今の位置と大きさ、旗に SWP_NOREDRAW を足し、クライアントが変わらなければ SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE も
//!   足す。変われば既定の処理が WM_MOVE と WM_SIZE を送る) を送り、メニューがあれば最後に WM_UAHINITMENU を送る。
//!   メニューつきのウィンドウの WM_NCCALCSIZE の既定の処理は WM_UAHINITMENU を送り、まだ計っていないメニューなら
//!   項目ごとの WM_UAHMEASUREMENUITEM も送る ([`crate::win::user32::menu::calc_size`])。
//! - SetMenu はメニューを替えて TRUE。外したメニューは壊さない。メニューでないハンドルは何も送らずに FALSE と
//!   ERROR_INVALID_MENU_HANDLE。DrawMenuBar は TRUE。
//! - 最後のエラー (guest/menuicon.golden の手続きに入ったときのエラー): プロセスで最初に枠を変える SetMenu・DrawMenuBar は
//!   WM_WINDOWPOSCHANGED の後、WM_UAHINITMENU の前に 0 にする。WM_UAHMEASUREMENUITEM の既定の処理も 0 にする (計って
//!   いない最上段の項目のあるメニューを並べるとき)。他は変えない。
//! - ウィンドウで最初に枠を変える SetMenu・DrawMenuBar は、最後に WM_GETICON を ICON_SMALL2・ICON_SMALL・ICON_BIG の順に
//!   送る (guest/menuicon.golden・killmenu.golden)。
//! - WM_UAHINITMENU の UAHMENU の旗は、メニューの今の旗 ([`crate::win::user32::menu::Bar`])。
//!
//! 測っていない使い方 (無いウィンドウ、別のスレッドのウィンドウ、見えるウィンドウ、枠を測っていない様式 (子の
//! ウィンドウなど)) は `Unsupported`。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::user32::Hwnd;
use crate::win::user32::defproc::{WM_ERASEBKGND, WM_NCPAINT};
use crate::win::user32::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use crate::win::user32::menu::WindowMenu;
use crate::win::user32::msg::Dispatcher;
use crate::win::user32::seq::{self, Check, Done, Param, Send, Step, WindowPos};
use crate::end::End;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::win::user32::family::WS_CHILD;
use crate::win::user32::frame::{WS_POPUP, captioned};

/// ウィンドウのメニューを替える関数。
pub static APIS: [Api; 2] = [
    api!(User32, "SetMenu", set_menu),
    api!(User32, "DrawMenuBar", draw_menu_bar),
];

/// WM_NCCALCSIZE。
const WM_NCCALCSIZE: u32 = 0x0083;
/// 枠を変える SetWindowPos の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED)。
pub(in crate::win::user32) const SWP_FRAME: u32 = 0x0037;
/// SWP_NOZORDER。
const SWP_NOZORDER: u32 = 0x0004;
/// 隠れたウィンドウの WM_WINDOWPOSCHANGED に足す旗 (SWP_NOREDRAW)。
const SWP_NOREDRAW: u32 = 0x0008;
/// WM_NCCALCSIZE の WINDOWPOS の旗 (クライアントが変わっても SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE が付く。Windows 実機
/// guest/setmenu.golden の pos_flags)。
const SWP_CALC: u32 = SWP_FRAME | SWP_NOREDRAW | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;

/// 枠を変える列を始めるウィンドウを確かめる。
///
/// # 契約
/// - 拒む: 無いウィンドウ、別のスレッドのウィンドウ、見えるウィンドウ、枠を測っていない様式 (子のウィンドウなど。[`crate::win::user32::frame::window_insets`]) なら `End`
/// - 後: 列を始められる
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, At, u32) -> Result<(), End>)]
fn framable(ctx: &Ctx<'_, '_, User>, api: &'static str, at: At, hwnd: u32) -> Result<(), End> {
    let window = ctx.dll().window(hwnd).ok_or(unsupported(api, User32Case::MissingWindow))?;
    if window.thread != at.thread {
        return Err(unsupported(api, User32Case::OtherThreadsWindow));
    }
    if window.visible {
        return Err(unsupported(api, User32Case::VisibleWindow));
    }
    crate::win::user32::frame::window_insets(api, window)?;
    Ok(())
}

/// 枠を変える SetWindowPos の形: WM_WINDOWPOSCHANGING の旗と後ろの窓、WM_NCCALCSIZE の WINDOWPOS の旗、
/// WM_WINDOWPOSCHANGED の旗 (クライアントの変わらないときの SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE の前)、最初に最後のエラーを
/// 0 にするか、枠を描き直すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) struct Reframe {
    /// WM_WINDOWPOSCHANGING の旗 (渡した旗)。
    pub requested: u32,
    /// WM_WINDOWPOSCHANGING・WM_NCCALCSIZE・WM_WINDOWPOSCHANGED の WINDOWPOS の後ろの窓。
    pub after: u32,
    /// WM_NCCALCSIZE の WINDOWPOS の旗。
    pub calc: u32,
    /// WM_WINDOWPOSCHANGED の旗。
    pub placed: u32,
    /// 列の初めに最後のエラーを 0 にするか。
    pub cleared: bool,
    /// WM_NCCALCSIZE の後に WM_NCPAINT と WM_ERASEBKGND で描き直すか。
    pub redrawn: bool,
}

impl Reframe {
    /// Z 順を変えずに枠だけを変える形 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED)。
    ///
    /// # 契約
    /// - 後: WINDOWPOS の後ろの窓は `after` のまま、WM_WINDOWPOSCHANGED の旗は SWP_NOREDRAW を、WM_NCCALCSIZE の旗はさらに SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE を足し、最後のエラーは変えない @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests swpnoz::the_default_host_matches_windows) @kani(user_frame_request)
    ///
    /// 篩型で絞らない: 後ろの窓はどの値でも (写すだけ)
    #[flux_rs::spec(fn(u32) -> Reframe)]
    pub const fn unordered(after: u32) -> Reframe {
        Reframe { requested: SWP_FRAME, after, calc: SWP_CALC, placed: SWP_FRAME | SWP_NOREDRAW, cleared: false, redrawn: false }
    }
}

/// SetMenu・DrawMenuBar の枠を変える形 (guest/setmenu.golden)。
const MENU_REFRAME: Reframe = Reframe::unordered(0);

/// 枠が画面の外にある見えるウィンドウの DrawMenuBar の形 (旗に SWP_NOREDRAW が付かない。guest/fullwin.golden の widebar)。
const OFF_SCREEN_REFRAME: Reframe = Reframe { requested: SWP_FRAME, after: 0, calc: SWP_FRAME | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE, placed: SWP_FRAME, cleared: false, redrawn: false };

/// 枠の見えるウィンドウの DrawMenuBar の形 (枠の外は描き直さない。guest/drawbar.golden の bar・bar.again)。
const VISIBLE_REFRAME: Reframe = Reframe { redrawn: true, ..OFF_SCREEN_REFRAME };

/// 枠を描き直す形を測った見えるウィンドウか: 呼んだスレッドの活性の、題名の欄とメニューの行のあるポップアップで、もうアイコンを
/// 尋ねていて、見える子が無い (体験版 4025 の初めての起動、guest/drawbar.golden)。
///
/// # 契約
/// - 後: 上の形なら真 @test(sake::guests drawbar::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (ウィンドウを探すだけ)
#[flux_rs::spec(fn(&Ctx<User>, At, u32) -> bool)]
fn frame_redrawn(ctx: &Ctx<'_, '_, User>, at: At, hwnd: u32) -> bool {
    let user = ctx.dll();
    user.window(hwnd).is_some_and(|window| {
        let form = window.style & (WS_CHILD | WS_POPUP) == WS_POPUP && captioned(window.style) && super::init::has_row(user, window);
        let settled = window.visible && window.caption_icons_asked && user.desktop.activation.active() == Some(Hwnd(hwnd));
        window.thread == at.thread && form && settled && !window.children.iter().any(|child| user.window(child.0).is_some_and(|child| child.visible))
    })
}

/// 枠 (メニューの行を含む) の点が画面に一つも無い、呼んだスレッドの見えるウィンドウで、枠を変えてもアイコンを尋ねないか。描き直す
/// 枠が無いので、隠れたウィンドウと同じく WM_NCPAINT も WM_ERASEBKGND も送らない (画面の全体へ広げた体験版 2199 の
/// ウィンドウ、guest/fullwin.golden の widebar。枠もメニューも無い全画面の体験版 4025 のポップアップ、guest/fulldraw.golden の bar)。
///
/// # 契約
/// - 後: 上の形で、メニューがあるか題名の欄の無いものなら真 @test(sake::guests fullwin::the_default_host_matches_windows) @test(sake::guests fulldraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (ウィンドウを探すだけ)
#[flux_rs::spec(fn(&Ctx<User>, At, u32) -> bool)]
fn framed_off_screen(ctx: &Ctx<'_, '_, User>, at: At, hwnd: u32) -> bool {
    ctx.dll().window(hwnd).is_some_and(|window| {
        let measured = if window.menu.is_some() { window.caption_icons_asked } else { !captioned(window.style) };
        window.thread == at.thread && window.visible && measured && super::super::grow::frame_hidden(window, ctx.dll().desktop.screen)
    })
}

/// ウィンドウ `hwnd` の枠を渡した位置のまま変える形。
///
/// # 契約
/// - 拒む: 枠の見えない見えるウィンドウ ([`framed_off_screen`]) と枠を描き直すウィンドウ ([`frame_redrawn`]) の他の、[`framable`] の拒むウィンドウなら `End`
/// - 後: 枠の見えない見えるウィンドウは [`OFF_SCREEN_REFRAME`]、枠を描き直すウィンドウは [`VISIBLE_REFRAME`]、隠れたウィンドウは [`MENU_REFRAME`] @test(sake::guests fulldraw::the_default_host_matches_windows) @test(sake::guests setmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (ウィンドウを探すだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32) -> Result<Reframe, End>)]
fn reframe_in_place(ctx: &Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<Reframe, End> {
    let at = ctx.at();
    if framed_off_screen(ctx, at, hwnd) {
        return Ok(OFF_SCREEN_REFRAME);
    }
    if frame_redrawn(ctx, at, hwnd) {
        return Ok(VISIBLE_REFRAME);
    }
    framable(ctx, api, at, hwnd)?;
    Ok(MENU_REFRAME)
}

/// 枠を変える列 (WM_WINDOWPOSCHANGING・WM_NCCALCSIZE・(描き直すなら WM_NCPAINT・WM_ERASEBKGND・) WM_WINDOWPOSCHANGED と、メニューがあれば WM_UAHINITMENU、
/// ウィンドウで最初なら WM_GETICON) を始める。
///
/// # 契約
/// - 前: [`framable`] が通ったウィンドウ
/// - 拒む: 列を処理できなければ `End`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 移す先を今の長方形にし、Windows と同じ順の列を `reframe` の旗と後ろの窓で始める (`reframe.cleared` なら初めに最後のエラーを 0 にする)。題名の欄があれば、プロセスで最初に枠を変えるか題名の欄のアイコンを尋ねるなら WM_WINDOWPOSCHANGED の後で最後のエラーを 0 にし、ウィンドウでまだアイコンを尋ねていない (`caption_icons_asked`) なら最後に WM_GETICON を ICON_SMALL2・ICON_SMALL・ICON_BIG の順に送る。送り終えたら `done` へ進む @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests menuicon::the_default_host_matches_windows) @test(sake::guests sysmenuthick::the_default_host_matches_windows) @test(sake::guests ownedpop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先と枠を変えた印を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Reframe, Done) -> Result<Reply, End>)]
fn frame_changed(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, reframe: Reframe, done: Done) -> Result<Reply, End> {
    let at = ctx.at();
    let window = ctx.dll().windows.get(&hwnd).ok_or(crate::win::state("枠を変えるウィンドウが無い"))?;
    let (rect, client, menu) = (window.window, window.client, super::init::has_row(ctx.dll(), window));
    // WM_NCCALCSIZE の前 (WM_NCCREATE の中) に枠を変えると、題名の欄の枠の用意が初めに最後のエラーを 0 にする
    // (Windows 実機 guest/vclform.golden の nccreate.setmenu)。
    let titled = captioned(window.style);
    // 題名の欄の無いウィンドウは、アイコンも最後のエラーも変えない (Windows 実機 guest/ownedpop.golden の pos.top)。
    let asks = if titled { super::super::caption::ask_icons_once(ctx.dll_mut(), hwnd) } else { super::super::caption::IconsAsked::default() };
    ctx.dll_mut().placing.insert(hwnd, rect);
    let prepares = ctx.dll_mut().windows.get_mut(&hwnd).is_some_and(|window| window.border.prepare()) && titled;
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd, message, wparam, lparam, check });
    let Reframe { requested, after, calc, placed, cleared, redrawn } = reframe;
    let mut steps = Vec::new();
    if cleared || prepares {
        steps.push(Step::Succeed);
    }
    steps.extend([
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd, after, rect: [0; 4], flags: requested }), Check::Nothing),
        send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd, after, flags: calc }, Check::CalcSize(hwnd)),
    ]);
    if redrawn {
        steps.extend([
            send(WM_NCPAINT, Param::Repaint(hwnd), Param::Value(0), Check::Nothing),
            send(WM_ERASEBKGND, Param::UpdateDc, Param::Value(0), Check::Erase(hwnd)),
        ]);
    }
    steps.extend([
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Framed { hwnd, client, after, flags: placed }, Check::Nothing),
    ]);
    if asks.first_in_process {
        steps.push(Step::Succeed);
    }
    if menu {
        steps.push(super::init::init_step(hwnd));
    }
    if asks.first_in_window {
        steps.extend(super::super::caption::icon_steps(hwnd));
    }
    seq::run(ctx, at.thread, steps, done)
}

/// DispatchMessageA の WM_DWMNCRENDERINGCHANGED (0): 手続きへ送る前に、SetMenu と同じ枠を変える列を送る (題名の欄を除いた
/// ウィンドウ。隠れたままなら guest/fullpop.golden の hide の後、見えてからなら guest/fulldraw.golden の bar の後)。
///
/// # 契約
/// - 拒む: メニューの行のあるウィンドウ、まだアイコンを尋ねていないウィンドウ、[`reframe_in_place`] の拒むウィンドウなら `End` (測っていない)
/// - 後: 枠を変える列 ([`frame_changed`]) を始め、終えたら WM_DWMNCRENDERINGCHANGED (0) を手続きへ送ってその答えを返す @test(sake::guests fullpop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (ウィンドウを探すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Dispatcher) -> Result<Reply, End>)]
pub(in crate::win::user32) fn rendering_lost(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, caller: Dispatcher) -> Result<Reply, End> {
    const API: &str = "DispatchMessageA";
    if !ctx.dll().window(hwnd.0).is_some_and(|window| window.menu.is_none() && window.caption_icons_asked) {
        return Err(unsupported(API, User32Case::RenderingLostOtherWindow));
    }
    let reframe = reframe_in_place(ctx, API, hwnd.0)?;
    frame_changed(ctx, hwnd, reframe, Done::RenderingLost { hwnd, caller })
}

/// 枠を変える SetWindowPos (SWP_FRAMECHANGED) の列を `reframe` の形で始める。
///
/// # 契約
/// - 拒む: [`framable`] の拒むウィンドウ、題名の欄のあるウィンドウでプロセスでまだ枠を変えていない (最後のエラーを 0 にする所を測っていない)、活性にしてから初めて Z 順を渡す ([`crate::win::user32::Local::unsorted`]) なら `End`
/// - 後: 枠を変える列 ([`frame_changed`]) を `reframe` の形で始めて TRUE @test(sake::guests sysmenuthick::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, Reframe) -> Result<Reply, End>)]
pub(in crate::win::user32) fn reframe(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: u32, reframe: Reframe) -> Result<Reply, End> {
    let at = ctx.at();
    framable(ctx, api, at, hwnd)?;
    if !ctx.dll().local.caption_icons_loaded && ctx.dll().window(hwnd).is_some_and(|window| captioned(window.style)) {
        return Err(unsupported(api, User32Case::FirstFrameChangeInProcess));
    }
    if reframe.requested & SWP_NOZORDER == 0 && ctx.dll().local.unsorted == Some(Hwnd(hwnd)) {
        return Err(unsupported(api, User32Case::ReframeUnsorted));
    }
    frame_changed(ctx, Hwnd(hwnd), reframe, Done::Value(TRUE))
}

/// 子のウィンドウ (WS_POPUP の無い WS_CHILD) への SetMenu の最後のエラー。
///
/// Windows 実機 (guest/childmenu.golden、見える子と隠れた子): 何も送らずに FALSE。メニューでない値なら
/// ERROR_INVALID_MENU_HANDLE、NULL とメニューなら ERROR_CHILD_WINDOW_MENU (メニューの確かめが先)。
///
/// # 契約
/// - 拒む: 子のウィンドウでなければ `None`
/// - 後: メニューが正しい (NULL かメニュー) なら ERROR_CHILD_WINDOW_MENU、他は ERROR_INVALID_MENU_HANDLE @kani(user_child_window_menu) @test(sake::guests childmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, bool) -> Option<WinError>)]
pub(in crate::win::user32) const fn child_menu_error(style: u32, menu_valid: bool) -> Option<WinError> {
    if style & (WS_CHILD | WS_POPUP) != WS_CHILD {
        return None;
    }
    Some(if menu_valid { WinError::CHILD_WINDOW_MENU } else { WinError::INVALID_MENU_HANDLE })
}

/// # 契約
/// - 拒む: [`framable`] の拒むウィンドウ (子のウィンドウを除く)、kome の失敗なら `End`
/// - 後: 子のウィンドウは何も送らずに [`child_menu_error`] の最後のエラーで FALSE。メニューでないハンドルは何も送らずに ERROR_INVALID_MENU_HANDLE で FALSE。他はウィンドウのメニューを替え (外したメニューは壊さない)、枠を変える列 ([`frame_changed`]) を始めて TRUE @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests setmenuerr::the_default_host_matches_windows) @test(sake::guests childmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メニューを替えた後で列を始める途中で止まる
/// - 順序: メニューを替えてから列を始める (WM_NCCALCSIZE は新しいメニューで並べる)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn set_menu(ctx: &mut Ctx<'_, '_, User>, (hwnd, menu): (u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "SetMenu";
    let child = ctx.dll().window(hwnd).filter(|window| window.thread == at.thread).and_then(|window| child_menu_error(window.style, menu == 0 || ctx.dll().menus.get(menu).is_some()));
    if let Some(error) = child {
        return ctx.fail(error, FALSE);
    }
    framable(ctx, API, at, hwnd)?;
    if menu != 0 && ctx.dll().menus.get(menu).is_none() {
        return ctx.fail(WinError::INVALID_MENU_HANDLE, FALSE);
    }
    let handle = Hwnd(hwnd);
    let placed = (menu != 0).then(|| WindowMenu { handle: menu, items: Vec::new() });
    let before = ctx.dll_mut().windows.get_mut(&handle).and_then(|window| core::mem::replace(&mut window.menu, placed));
    if let Some(before) = before {
        ctx.dll_mut().menus.release(before.handle);
    }
    frame_changed(ctx, handle, MENU_REFRAME, Done::Value(TRUE))
}

/// # 契約
/// - 拒む: [`reframe_in_place`] の拒むウィンドウなら `End`
/// - 後: 枠を変える列 ([`frame_changed`]) を始めて TRUE @test(sake::guests fulldraw::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows) @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests killmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn draw_menu_bar(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    const API: &str = "DrawMenuBar";
    let reframe = reframe_in_place(ctx, API, hwnd)?;
    frame_changed(ctx, Hwnd(hwnd), reframe, Done::Value(TRUE))
}

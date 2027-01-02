//! DefWindowProcA・DefWindowProcW: 手続きが既定の処理へ渡したメッセージ。二つは題名の文字種だけが違う。
//!
//! 枠の無いポップアップの既定の処理 (Windows 実機: guest/window.golden・guest/input.golden):
//! WM_NCHITTEST はウィンドウの中なら HTCLIENT、WM_SETCURSOR は [`super::setcursor`]、
//! WM_NCACTIVATE は TRUE、WM_ACTIVATE は活性化ならフォーカスを移し、WM_IME_SETCONTEXT は
//! WM_IME_NOTIFY (得たら IMN_OPENSTATUSWINDOW、失ったら IMN_CLOSESTATUSWINDOW) を送り、
//! WM_RBUTTONUP は WM_CONTEXTMENU を送り、WM_PAINT は描き直しを済ませる。

pub(super) use sake_user32_core::dispatching::WM_DWMNCRENDERINGCHANGED;
use crate::seq::Words;
use sake_user32_core::defwindow::{Act, Alt, Asked, Capture, Facts, Menus, NcFrame, Owner, act};
pub(super) use sake_user32_core::defwindow::{HTMENU, NF_QUERY, PRF_CLIENT};
use sake_user32_core::wm::WM_SYSCOMMAND;
use sake_num::{Absent, OrAbsent};
use sake::win::args::{Lparam, MessageNumber, Wparam};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
mod context;
mod nc;
mod position;
mod text;
pub(crate) mod mdi;
mod wide;

pub(crate) use nc::nc_paint_menu;
use nc::{hit_test, nc_activate, nc_calc_size};
use text::{create_title, set_text, window_pos_changing};
pub(crate) use wide::{Copied, def_window_proc_row_a, def_window_proc_row_w, words};
use position::window_pos_changed;
pub(crate) use position::position_steps;

use super::api::WM_USER;
use super::destroy::begin_destroy;
use super::retrieve::MA_ACTIVATE;
use super::seq::{self, Check, Done, Effect, Param, Send, Step, WM_IME_NOTIFY};
use super::{Encoding, Hwnd, Point, Rect};
use sake::end::End;
use sake::run::CodePage;
use sake::win::api::{TRUE, unsupported};
use sake::win::callback::{Arg, Then};
use sake::win::error::WinError;
use sake::win::{Reply, state};

pub(super) use sake_user32_core::control::paint::{WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC};

pub(super) use sake_user32_core::wm::{WM_ERASEBKGND, WM_GETICON, WM_NCPAINT, WM_NCUAHDRAWCAPTION, WM_NOTIFY, WM_NOTIFYFORMAT, WM_PRINTCLIENT, WM_SETTEXT, WM_SHOWWINDOW, WM_STYLECHANGED, WM_STYLECHANGING};
/// 大きいアイコンを替えたときの WM_NCUAHDRAWCAPTION の wParam (DC_ICON | DC_TEXT と、名前の無い 0x2000。活性かによらない。
/// Windows 実機 guest/iconvis.golden)。
pub(super) const ICON_CAPTION: u32 = 0x200C;
use sake_user32_core::wm::WM_CONTEXTMENU;
/// IMN_CLOSESTATUSWINDOW・IMN_OPENSTATUSWINDOW。
const IMN_CLOSESTATUSWINDOW: u32 = 0x0001;
const IMN_OPENSTATUSWINDOW: u32 = 0x0002;
/// SIZE_RESTORED。
pub(super) const SIZE_RESTORED: u32 = 0;
/// SIZE_MAXIMIZED。
const SIZE_MAXIMIZED: u32 = 2;
/// SIZE_MINIMIZED。
const SIZE_MINIMIZED: u32 = 1;
/// WM_STYLECHANGING・WM_STYLECHANGED。
/// WM_NOTIFYFORMAT の答え NFR_ANSI と、番号。
pub(super) const NFR_ANSI: u32 = 1;
/// WINDOWPOS の flags の位置 (7 番目の語)。
const WINDOWPOS_WORDS: usize = 7;

/// # 契約
/// - 拒む: [`def_window_proc`] の拒むもの
/// - 後: [`def_window_proc`] の A 版 @test(sake::guests wintext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`def_window_proc`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(super) fn def_window_proc_a(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    def_window_proc(ctx, Encoding::Ansi, args, None)
}

/// # 契約
/// - 拒む: [`def_window_proc`] の拒むもの
/// - 後: [`def_window_proc`] の W 版 @test(sake::guests widewin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`def_window_proc`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(super) fn def_window_proc_w(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    def_window_proc(ctx, Encoding::Wide, args, None)
}

/// 無いウィンドウには 0。あればメッセージごとに 文字種 `encoding` の既定の処理 (題名を覚える、壊し始める、焦点を移す、消去と検証、当たり判定、WM_CONTEXTMENU を送る) をし、その答え。ゲストのメモリを読めなければ access violation を上げる。
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, (Hwnd, MessageNumber, Wparam, Lparam), Option<&Copied>) -> Result<Reply, End>)]
fn def_window_proc(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam), copied: Option<&Copied>) -> Result<Reply, End> {
    let at = ctx.at();
    let api = encoding.def_proc();
    super::wintext::same_encoding(ctx, api, encoding, hwnd, (message, sake::win::portable::MessageWparam(u64::from(wparam.0))))?;
    // 呼ばれた時点のウィンドウの値 (面の画素は複製しない)。
    let Some((atom, frame, client_rect)) = ctx.dll().window(hwnd.0).map(|window| (window.atom, window.window, window.client())) else {
        return Ok(Reply::Return(0));
    };
    let handle = hwnd;
    let asked = Asked { message: message.0, wparam: wparam.0, lparam: lparam.0 };
    let act = act(asked, &Seen { user: ctx.dll(), window: handle }).map_err(|case| unsupported(api, case))?;
    match act {
        Act::Nothing => Ok(Reply::Return(0)),
        Act::Agree => Ok(Reply::Return(TRUE)),
        Act::ActivateOnClick => Ok(Reply::Return(MA_ACTIVATE)),
        Act::AskParent(parent) => super::api::send(ctx, parent, message.0, Arg::Value(wparam.0), Arg::Value(lparam.0), Then::Result),
        Act::CreateTitle => create_title(ctx, encoding, handle, lparam.0, copied),
        Act::SetText => set_text(ctx, encoding, handle, lparam.0),
        Act::OwnerShown(owner) => super::family::owned::parent_shown(ctx, handle, owner == Owner::Opening),
        Act::Close => begin_destroy(ctx, hwnd.0, sake::win::step::MessageAnswer::short(0)),
        Act::SystemCommand => super::syscommand::system_command(ctx, handle, wparam.0, lparam.0),
        Act::AltKey(Alt::Pressed) => {
            ctx.dll_mut().desktop.alt_tap = Some(handle);
            Ok(Reply::Return(0))
        }
        Act::AltKey(Alt::Released) => alt_released(ctx, handle),
        Act::MenuBarPressed => {
            let send = Send::values(handle, Words { message: WM_SYSCOMMAND, wparam: super::syscommand::SC_MOUSEMENU_BAR, lparam: lparam.0 });
            seq::run(ctx, at.thread, vec![Step::Send(send)], Done::Value(0))
        }
        Act::PosChanged => window_pos_changed(ctx, handle, lparam.0, copied, client_rect),
        // 大きさの変わりうる (SWP_NOSIZE の無い) 重なるウィンドウには WM_GETMINMAXINFO を送り、答えの範囲に移す先の
        // 長方形を収める (Windows 実機 guest/movewin.golden: WM_WINDOWPOSCHANGING の中で送る)。
        Act::PosChanging => window_pos_changing(ctx, handle, lparam.0, copied),
        Act::NcActivate => nc_activate(ctx, handle, wparam.0),
        Act::NcPaint => super::child::nonclient::paint(ctx, api, handle, wparam.0),
        Act::Activated => {
            if ctx.dll().desktop.activation.active() != Some(handle) {
                return Err(unsupported(api, User32Case::ActivateInactiveWindow));
            }
            seq::run(ctx, at.thread, vec![Step::FocusActivated(handle)], Done::Value(0))
        }
        Act::SyncPaint => super::across::sync_paint(ctx, handle, wparam.0),
        Act::ImeSetContext => ime_set_context(ctx, handle, wparam.0),
        Act::ColorBrush => super::dialog::own_class::color_brush(ctx, message.0, wparam.0).map(Reply::Return).ok_or(unsupported(api, User32Case::OtherLowMessage)),
        Act::Erase => erase_client(ctx, atom, wparam.0, client_rect.size()),
        Act::Paint => paint(ctx, handle),
        Act::HitTest => hit_test(ctx, api, handle, Point::from_words(lparam.0), frame, client_rect),
        Act::NcCalcSize => nc_calc_size(ctx, api, handle, [wparam.0, lparam.0]),
        Act::StyleChanged => super::caption::style_changed(ctx, api, handle, [wparam.0, lparam.0]),
        Act::NotifyFormat => Ok(Reply::Return(crate::inherited::listview::notify_format(ctx.dll().encoding(handle)))),
        Act::QueryUiState => super::derived::query_ui_state(ctx.dll(), handle),
        Act::ChangeUiState => super::derived::change_ui_state(ctx, handle, [wparam.0, lparam.0]),
        Act::UpdateUiState => super::derived::update_ui_state(ctx, handle, [wparam.0, lparam.0]),
        Act::InitMenu => super::menu::init::init_menu(ctx, handle, lparam.0),
        Act::MeasureMenuItem => super::menu::measure_item(ctx, lparam.0, copied),
        Act::MenuItemDrawn => menu_item_drawn(ctx),
        Act::GetText => super::wintext::default_get_text(ctx, encoding, handle, wparam.0, lparam.0),
        Act::TextLength => super::wintext::default_text_length(ctx, encoding, handle).map(Reply::Return),
        Act::GetIcon => super::caption::get_icon(ctx, api, handle, wparam.0),
        Act::SetIcon => super::caption::set_icon(ctx, api, handle, [wparam.0, lparam.0]),
        Act::SetCursor => super::setcursor::default_set_cursor(ctx, api, handle, wparam.0, lparam.0),
        Act::ContextMenu => context::menu_after_right_button(ctx, at.thread, hwnd, lparam.0, client_rect)}
}

/// 判断が問うものを user32 の状態から答える。
struct Seen<'a> {
    user: &'a User,
    window: Hwnd}

impl Facts for Seen<'_> {
    fn menus(&self) -> Menus {
        if self.user.draws_no_menus() { Menus::Undrawn } else { Menus::Drawn }
    }
    fn nc_frame(&self) -> NcFrame {
        if super::child::nonclient::paints(self.user, self.window.0) { NcFrame::Painted } else { NcFrame::Bare }
    }
    fn parent(&self) -> Option<Hwnd> {
        self.user.parent_of(self.window)
    }
    fn capture(&self) -> Capture {
        if self.user.desktop.capture.is_some() { Capture::Held } else { Capture::Free }
    }
}

/// Alt を離した: 押したのもこのウィンドウの既定の処理に渡っていれば SC_KEYMENU を送る。
///
/// # 契約
/// - 拒む: 列を始められなければ `End`
/// - 後: 覚えた押しを忘れて、上のとおりなら送り、0 @test(sake::guests menubar::the_default_host_matches_windows)
fn alt_released(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    if ctx.dll_mut().desktop.alt_tap.take() != Some(handle) {
        return Ok(Reply::Return(0));
    }
    let send = Send::values(handle, Words { message: WM_SYSCOMMAND, wparam: super::syscommand::SC_KEYMENU, lparam: 0 });
    seq::run(ctx, thread, vec![Step::Send(send)], Done::Value(0))
}

/// WM_PAINT の既定の処理。BeginPaint と EndPaint と同じ: 枠を描いていない子なら WM_NCPAINT を、消去を求められていれば
/// WM_ERASEBKGND を送り、更新の領域を空にする。
///
/// # 契約
/// - 拒む: 描くウィンドウが無いか、枠の領域を作れないか、列を始められなければ `End`
/// - 後: 上の列を始めて 0 @test(sake::guests gui::the_default_host_matches_windows)
fn paint(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let mut steps = Vec::new();
    let paint = ctx.dll_mut().paints.get_mut(handle).ok_or(state("描くウィンドウが無い"))?;
    let (erase, unframed) = (paint.erase, paint.border.painted().then(|| paint.update.clone()));
    if let Some(update) = unframed {
        let region = super::exposure::frame_region(ctx, handle, &update)?;
        steps.push(super::child::frame_step(handle, region));
    }
    if erase {
        steps.push(Step::Send(Send { hwnd: handle, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(handle) }));
    }
    steps.push(Step::Effect(Effect::Validate(handle)));
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// WM_ERASEBKGND の既定の処理: クラス `atom` のブラシがあれば DC `dc` でクライアントの全体 (幅と高さ) を塗って 1、無ければ何もせず 0
/// (Windows 実機 guest/showframed.golden・gui.golden)。システムの色の番号 + 1 のブラシはその色で塗る (guest/othershow.golden の pixel.inside)。
///
/// # 契約
/// - 拒む: 塗れないブラシか DC なら `End`
/// - 後: 上の答え @test(sake::guests showframed::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, u16, u32, sake_geom::Size<u32>) -> Result<Reply, End>)]
fn erase_client(ctx: &mut Ctx<'_, '_, User>, atom: u16, dc: u32, sake_geom::Size { width, height }: sake_geom::Size<u32>) -> Result<Reply, End> {
    let background = ctx.dll().local.classes.get(&atom).map(|class| class.background).absent(Absent::NotFound, 0);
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
/// - 後: 上の答え @test(sake::guests japan::imestatus::the_japanese_host_matches_windows) @test(sake::guests showpopcap::the_default_host_matches_windows) @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests input::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
fn ime_set_context(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, wparam: u32) -> Result<Reply, End> {
    let at = ctx.at();
    match ctx.core().code_page {
        CodePage::Japanese => return Ok(Reply::Return(0)),
        CodePage::Western => {}
    }
    if ctx.dll().ime_detached(handle) || ctx.dll().ime_windows.status_closed(at.thread) {
        return Ok(Reply::Return(0));
    }
    ctx.dll().window(handle.0).ok_or(sake::win::state("WM_IME_SETCONTEXT のウィンドウが無い"))?;
    if !ctx.dll().marks.ime_status_open(handle) {
        return Ok(Reply::Return(0));
    }
    let notify = if wparam != 0 { IMN_OPENSTATUSWINDOW } else { IMN_CLOSESTATUSWINDOW };
    seq::run(ctx, at.thread, vec![Step::Send(Send::values(handle, Words { message: WM_IME_NOTIFY, wparam: notify, lparam: 0 }))], Done::Value(0))
}


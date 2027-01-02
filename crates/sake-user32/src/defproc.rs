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
use sake_user32_core::template::Styles;
use sake_user32_core::wm::WM_SYSCOMMAND;
use sake_num::{Absent, OrAbsent};
use sake::win::args::{Lparam, MessageNumber, Wparam};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::guest::Va;
mod context;
mod position;
pub(crate) mod mdi;
mod wide;

pub(crate) use wide::{Copied, def_window_proc_row_a, def_window_proc_row_w, words};
use wide::window_pos_flags;
use position::window_pos_changed;
pub(crate) use position::position_steps;

use super::api::{WM_GETMINMAXINFO, WM_USER};
use super::destroy::begin_destroy;
use super::retrieve::{HTCLIENT, MA_ACTIVATE};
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
/// DrawCaption の旗 DC_ACTIVE。
const DC_ACTIVE: u32 = 0x0001;
/// DrawCaption の旗 DC_TEXT。
const DC_TEXT: u32 = 0x0008;
/// 大きいアイコンを替えたときの WM_NCUAHDRAWCAPTION の wParam (DC_ICON | DC_TEXT と、名前の無い 0x2000。活性かによらない。
/// Windows 実機 guest/iconvis.golden)。
pub(super) const ICON_CAPTION: u32 = 0x200C;
use sake_user32_core::wm::WM_CONTEXTMENU;
/// IMN_CLOSESTATUSWINDOW・IMN_OPENSTATUSWINDOW。
const IMN_CLOSESTATUSWINDOW: u32 = 0x0001;
const IMN_OPENSTATUSWINDOW: u32 = 0x0002;
/// HTNOWHERE。
const HTNOWHERE: u32 = 0;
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

/// 題名を `title` の文字列にする (NULL なら空)。
///
/// # 契約
/// - 拒む: [`super::wintext::read_title`] の拒む題名、資源の番号の題名なら `End`
/// - 後: ウィンドウの題名を替えて TRUE。読めなければ access violation @test(sake::guests widewin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 文字列を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Hwnd, u32) -> Result<Reply, End>)]
fn set_title(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, handle: Hwnd, title: u32) -> Result<Reply, End> {
    let text = match super::wintext::read_title(ctx, encoding, title)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if let Some(window) = ctx.dll_mut().windows.get_mut(handle) {
        window.text = text;
    }
    Ok(Reply::Return(TRUE))
}

/// SWP_NOSIZE。
const SWP_NOSIZE: u32 = 0x0001;
/// WS_POPUP・WS_CHILD。
const WS_POPUP_OR_CHILD: u32 = 0xC000_0000;

/// WM_WINDOWPOSCHANGING の既定の処理が WM_GETMINMAXINFO を送るか: SWP_NOSIZE があれば送らず、無ければ重なるウィンドウ
/// (WS_POPUP も WS_CHILD も無い) には送り (guest/movewin.golden)、ポップアップ (WS_POPUP があり WS_CHILD が無い) と
/// 子 (WS_CHILD があり WS_POPUP が無い) には送らない (guest/swpmove.golden・qlieconf.golden)。
///
/// # 契約
/// - 拒む: SWP_NOSIZE が無く、WS_POPUP と WS_CHILD の両方を持つウィンドウ (Windows で測っていない) なら `Err(WindowPosSizeOtherStyle)` @kani(user_changing_sizes)
/// - 後: 上の答え @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests swpmove::the_default_host_matches_windows) @kani(user_changing_sizes)
#[flux_rs::spec(fn(u32, u32) -> bool)]
pub(super) const fn changing_sizes(flags: u32, style: u32) -> bool {
    flags & SWP_NOSIZE == 0 && style & WS_POPUP_OR_CHILD == 0
}

/// DefWindowProcA(WM_WINDOWPOSCHANGING): [`changing_sizes`] が送ると言えば WM_GETMINMAXINFO を送り、答えの範囲に移す先の
/// 長方形を収める。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 送らなければ 0。送るなら WM_GETMINMAXINFO の列を始めて 0。WINDOWPOS を読めなければ access violation を上げる @test(sake::guests movewin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, Option<&Copied>) -> Result<Reply, End>)]
fn window_pos_changing(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, lparam: u32, copied: Option<&Copied>) -> Result<Reply, End> {
    let at = ctx.at();
    let flags = match window_pos_flags(ctx, lparam, copied)? {
        Ok(flags) => flags,
        Err(raise) => return Ok(raise),
    };
    let style = ctx.dll().window(handle.0).map(|window| window.style).absent(Absent::NotFound, 0);
    if !changing_sizes(flags, style) {
        return Ok(Reply::Return(0));
    }
    // 最小化するウィンドウも WM_GETMINMAXINFO を受けるが、長方形は追う大きさの範囲に収めない (guest/minimize.golden)。
    let check = if ctx.dll().iconics.minimized(handle) { Check::Nothing } else { Check::Track(handle) };
    seq::run(ctx, at.thread, vec![Step::Send(Send { hwnd: handle, message: WM_GETMINMAXINFO, wparam: Param::Value(0), lparam: Param::MinMax(handle), check })], Done::Value(0))
}

/// WM_NCCREATE の既定の処理: CREATESTRUCTA (`lparam`) の題名を覚える。
///
/// # 契約
/// - 拒む: [`set_title`] の拒むものなら `End`
/// - 後: 題名を覚えて TRUE。CREATESTRUCTA を読めなければ access violation を上げる @test(sake::guests window::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 題名を読むためにゲストのメモリを借りた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Hwnd, u32, Option<&Copied>) -> Result<Reply, End>)]
fn create_title(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, handle: Hwnd, lparam: u32, copied: Option<&Copied>) -> Result<Reply, End> {
    let fields = match words::<12>(ctx, lparam, copied)? {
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
/// - 失敗: 変えうる ctx — 題名を覚えた後で送れずに止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Hwnd, u32) -> Result<Reply, End>)]
fn set_text(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, handle: Hwnd, lparam: u32) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let reply = set_title(ctx, encoding, handle, lparam)?;
    let shown = ctx.dll().window(handle.0).is_some_and(|window| window.visible() && window.style & super::frame::WS_CAPTION == super::frame::WS_CAPTION);
    // wparam は DrawCaption の旗: 題名の文字 (DC_TEXT) と、活性なら DC_ACTIVE (Windows 実機で 9)。
    let active = ctx.dll().desktop.activation.active() == Some(handle) && !ctx.dll().desktop.activation.behind();
    let flags = DC_TEXT | if active { DC_ACTIVE } else { 0 };
    match reply {
        Reply::Return(TRUE) if shown => seq::run(ctx, thread, vec![Step::Send(Send::values(handle, Words { message: WM_NCUAHDRAWCAPTION, wparam: flags, lparam: 0 }))], Done::Value(TRUE)),
        Reply::Return(value) => Ok(Reply::Return(value)),
        reply @ (Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_)) => Ok(reply),
    }
}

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
        Act::ContextMenu => context::menu_after_right_button(ctx, at.thread, hwnd, lparam.0, client_rect),
    }
}

/// 判断が問うものを user32 の状態から答える。
struct Seen<'a> {
    user: &'a User,
    window: Hwnd,
}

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

/// WM_NCHITTEST の既定の処理: クライアントの中は HTCLIENT、枠の中はメニューの行か枠の当たり、外は HTNOWHERE。
///
/// # 契約
/// - 拒む: 枠の当たりを測っていないウィンドウなら `End`
/// - 後: 上の答え @test(sake::guests menubar::the_default_host_matches_windows)
fn hit_test(ctx: &Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, pt: Point, frame: Rect, client_rect: Rect) -> Result<Reply, End> {
    if client_rect.contains(pt) {
        return Ok(Reply::Return(HTCLIENT));
    }
    if !frame.contains(pt) {
        return Ok(Reply::Return(HTNOWHERE));
    }
    let era = super::frame::era(api, ctx.core())?;
    // メニューの行は HTMENU (guest/menubar.golden)。指した項目の絵は描けないので、メニューを絵を描かずに開く実行だけ。
    if ctx.dll().draws_no_menus()
        && let Some(window) = ctx.dll().window(handle.0).filter(|_| ctx.dll().bars.has(handle))
    {
        let insets = super::frame::window_insets(api, era, window, ctx.dll().roles.of(handle))?;
        let row = sake_user32_core::popup::Framed { frame, client: client_rect, border: insets.border, top: insets.top }.menu_row();
        if row.contains(pt) {
            return Ok(Reply::Return(HTMENU));
        }
    }
    let hit = ctx.dll().window(handle.0).and_then(|window| super::frompoint::default_hit(window, ctx.dll().bars.has(handle), era, pt));
    hit.map(Reply::Return).ok_or(unsupported(api, User32Case::NcHitTestOnFrame))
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

/// WM_NCACTIVATE の既定の処理: メニューの行のあるウィンドウは、wParam が 0 なら非活性の色で、他は活性の色で
/// メニューの行を描いて ([`super::menu::draw_steps`]) TRUE (Windows 実機 guest/showframed.golden)。メニューの行の無い
/// ウィンドウは、見えるかどうかによらず、題名の欄を用意する ([`super::caption::ask_icons`]): 題名の欄とシステムメニューのあるウィンドウで最初の WM_NCACTIVATE だけが WM_GETICON を
/// ICON_SMALL2・ICON_SMALL・ICON_BIG の順に送って TRUE (wParam に依らない)、二度目からは何も送らずに TRUE (起こされた子のプロセスでも同じ: guest/fgchain.golden。guest/ncactcap.golden・
/// showpopcap.golden・showpoparea.golden)。題名の欄の用意がプロセスで最初なら最後のエラーを 0 にする。道具のウィンドウ ([`super::frame::tool_window`]) は尋ねない (guest/ownedtool.golden)。項目の無いメニューの行は描かず非活性の印も立てない (guest/menulazy.golden)。他は何もせず TRUE。
///
/// # 契約
/// - 拒む: [`super::menu::draw_steps`] の拒むもの なら `End`
/// - 後: 上の答え @test(sake::guests showframed::the_default_host_matches_windows) @test(sake::guests hidfocus::the_default_host_matches_windows) @test(sake::guests ncactcap::the_default_host_matches_windows) @test(sake::guests showpopcap::the_default_host_matches_windows) @test(sake::guests showpoparea::the_default_host_matches_windows) @test(sake::guests fgchain::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
fn nc_activate(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, wparam: u32) -> Result<Reply, End> {
    let at = ctx.at();
    if ctx.dll().window(handle.0).is_some_and(|window| !ctx.dll().bars.has(handle) && super::frame::tool_window(Styles { style: window.style, ex_style: window.ex_style })) {
        return Ok(Reply::Return(TRUE));
    }
    match ctx.dll().window(handle.0).map(|_| super::menu::init::has_row(ctx.dll(), handle)) {
        // 題名の欄のアイコンをまだ尋ねていなければ、隠れていても見せるところでも、初めの WM_UAHINITMENU の後に尋ねる
        // (guest/swpmenu.golden・guest/fullwin.golden の show)。
        Some(true) => {
            let mut steps = super::menu::draw_steps(ctx, handle, wparam == 0)?;
            steps.insert(1, Step::AskIcons(handle));
            seq::run(ctx, at.thread, steps, Done::Value(TRUE))
        }
        Some(false) => {
            let steps = super::caption::ask_icons(ctx.dll_mut(), handle);
            // 二度目からは何も送らないので、列を始めない。
            if steps.is_empty() { Ok(Reply::Return(TRUE)) } else { seq::run(ctx, at.thread, steps, Done::Value(TRUE)) }
        }
        None => Ok(Reply::Return(TRUE)),
    }
}

/// メニューの行のある見えるウィンドウの WM_NCPAINT の既定の処理: 全体 (wParam 1) を描くときも領域を描くとき (メニューの行が
/// 領域の外でも。guest/fullwin.golden の widen) も、活性のウィンドウなら活性の色でメニューの行を描いて 0 (Windows 実機
/// guest/showframed.golden。前面でない活性のウィンドウも活性の色。持ち主にした箱の後ろの持ち主は非活性の色)。
///
/// # 契約
/// - 前: `handle` はメニューの行のある見えるウィンドウ @caller
/// - 拒む: wParam が 1 でも領域のハンドルでもない、[`super::menu::set::inactive_row`] の拒むウィンドウ、[`super::menu::draw_steps`] の拒むものなら `End`
/// - 後: 上の答え @test(sake::guests showframed::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn nc_paint_menu(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, wparam: u32) -> Result<Reply, End> {
    let at = ctx.at();
    if wparam != 1 && !super::needs::is_region(ctx, wparam) {
        return Err(unsupported(api, User32Case::PartialNcPaintWithMenu));
    }
    let inactive = super::menu::set::inactive_row(ctx, api, handle)?;
    let steps = super::menu::draw_steps(ctx, handle, inactive)?;
    seq::run(ctx, at.thread, steps, Done::Value(0))
}

/// WM_NCCALCSIZE の既定の処理: `lparam` の (wParam が 1 なら NCCALCSIZE_PARAMS の最初の) 長方形
/// (ウィンドウの長方形) をクライアントの長方形に縮める。メニューつきのウィンドウは、メニューの行を計るメッセージを送って
/// 並べてから、メニューの行も除いて縮める ([`super::menu::calc_size`])。
///
/// # 契約
/// - 拒む: wParam が 0 と 1 でないか、題名の欄が無くポップアップでもないメニューつきのウィンドウの wParam 1 で今のウィンドウの長方形と違う長方形か、ウィンドウの様式の枠を測っていないか、子でないウィンドウの枠の内側がスクロールバーより大きくないか、子の枠の内側の幅か高さが負なら `End`
/// - 後: 無いウィンドウには 0。題名の欄のあるウィンドウと棒のあるゲストのクラスの子の wParam 0 は最後のエラーを 0 にする @test(sake::guests childwinw::the_default_host_matches_windows)。メニューつきのウィンドウは計るメッセージの列を始める。他は長方形を枠とスクロールバーの幅だけ縮め、枠がなくても逆転した辺を補正して書き、0。読み書きできなければ access violation @test(sake::translated guest::frame::the_translated_run_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書いた後、書く途中か、計る DC を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, [u32; 2]) -> Result<Reply, End>)]
fn nc_calc_size(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, [wparam, lparam]: [u32; 2]) -> Result<Reply, End> {
    if wparam > 1 {
        return Err(unsupported(api, User32Case::NcCalcSizeOtherWparam));
    }
    let Some(window) = ctx.dll().window(hwnd.0) else { return Ok(Reply::Return(0)) };
    // 最小化したウィンドウのクライアントは、左上の空の長方形 (guest/minimize.golden)。
    if ctx.dll().iconics.minimized(hwnd) {
        let rect = match ctx.read_or_raise::<super::Rect>(Va::new(lparam))? {
            Ok(rect) => rect,
            Err(reply) => return Ok(reply),
        };
        let at = ctx.at();
        return super::frame::write_rect(ctx, at, lparam, Rect { right: rect.left, bottom: rect.top, ..rect }, 0);
    }
    // 項目の無いメニューのウィンドウには、メニューの行が無い (Windows 実機 guest/vclform.golden の nccreate.setmenu.empty)。
    // ゲストのクラスの子のウィンドウの枠 (guest/childwin.golden・ownedtool.golden・childmove.golden。枠を変える間の wParam 1 は guest/richview.golden)。
    let insets = if matches!(window.family, super::Family::Child { .. }) {
        // 元の手続きが自分で棒を描く欄と一覧は、見えていても測った (guest/wizmemo.ja-golden の move・listplain.golden)。
        let style = if ctx.dll().roles.of(hwnd).draws_bars() || super::child::nonclient::open_frame(ctx.dll(), hwnd) { sake_user32_core::control::calc::Bit { mask: super::api::WS_VISIBLE, on: false }.applied(window.style) } else { super::child::nonclient::frame_style(&ctx.dll().windows, window) };
        super::child::insets(sake_user32_core::template::Styles { style, ex_style: window.ex_style }).map_err(|case| unsupported(api, case))?
    } else {
        super::frame::window_insets(api, super::frame::era(api, ctx.core())?, window, ctx.dll().roles.of(hwnd))?
    };
    let menu = ctx.dll().bars.handle(hwnd).filter(|_| super::menu::init::has_row(ctx.dll(), hwnd));
    let (current, style, child) = (window.window, window.style, matches!(window.family, super::Family::Child { .. }));
    let captioned = super::frame::captioned(window.style);
    let popup = window.style & super::frame::WS_POPUP != 0;
    let barred_child = matches!(window.family, super::Family::Child { .. }) && matches!(ctx.dll().roles.of(hwnd), super::Role::Guest) && window.style & (super::child::WS_VSCROLL | super::child::WS_HSCROLL) != 0;
    // 題名の欄のあるウィンドウの wParam 0 の既定の処理は、初めに最後のエラーを 0 にする (Windows 実機 guest/createerr.golden の
    // second・menuicon.golden の w2〜w5: スレッドに他のウィンドウがあるときの作成)。
    // その前に WM_NCCREATE の中の SetMenu が枠を変えていれば変えない (guest/vclform.golden)。棒のあるゲストのクラスの子も同じ (guest/childwinw.golden)。RichEdit を引き継いだ欄は変えない (guest/rich20.golden・ctltwo.golden)。
    let first = ctx.dll_mut().paints.get_mut(hwnd).is_some_and(|paint| paint.border.prepare());
    if first && wparam == 0 && (captioned || barred_child) {
        ctx.set_last_error(sake_user32_core::childframe::sizing_error(style))?;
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
    let client = sake_user32_core::child::client_after_bars(insets.client(rect), style, child).ok_or(unsupported(api, User32Case::ScrollBarWiderThanClient))?;
    super::frame::write_rect(ctx, at, lparam, client, 0)
}

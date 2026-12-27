//! 枠つきのウィンドウの大きさ: GetSystemMetrics・AdjustWindowRectEx・AdjustWindowRect・GetWindowRect・
//! GetClientRect・ClientToScreen・ScreenToClient・GetMenu と、枠の幅 ([`insets`])・WM_GETMINMAXINFO の初めの値 ([`min_max`])。
//!
//! 96 DPI の Windows 実機で、題名の欄のある枠は左右と下が 8、上が 8 + 題名の欄の 23。
//! WS_THICKFRAME だけの枠は 7。点の移動と枠の拡張は 32 ビットで回る。

use sake_num::{Absent, OrAbsent};
use sake::win::args::{Bool32, Flags};
use sake_geom::Size;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::args::Hwnd;
use crate::User;
use sake::win::abi::{self, Guest};
use super::api::window_or_fail;
use super::{Point, Rect, Window};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, At, TRUE, unsupported};
use crate::desktop;
use sake_user32_core::cascade::{Area, Asked, Cascade, Corner, Extent};
use sake_user32_core::template::{self, Styles};
use sake::win::error::WinError;
use sake::win::{Reply, access_violation};

/// 枠の大きさの関数。
pub static APIS: [Api; 8] = [
    row!(User32, "GetSystemMetrics", portable get_system_metrics, FirstUse::Metrics, loads Metrics),
    row!(User32, "AdjustWindowRectEx", portable adjust_window_rect_ex, FirstUse::CALLED),
    row!(User32, "AdjustWindowRect", adjust_window_rect, FirstUse::CALLED),
    row!(User32, "GetWindowRect", portable get_window_rect, FirstUse::CALLED),
    row!(User32, "GetClientRect", portable get_client_rect),
    row!(User32, "ClientToScreen", portable client_to_screen),
    row!(User32, "ScreenToClient", portable screen_to_client),
    row!(User32, "GetMenu", portable get_menu),
];

/// WS_POPUP。
pub const WS_POPUP: u32 = 0x8000_0000;
/// WS_CLIPSIBLINGS。
pub(super) const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
/// WS_CLIPCHILDREN。
pub(super) const WS_CLIPCHILDREN: u32 = 0x0200_0000;
/// WS_SYSMENU。
pub(super) const WS_SYSMENU: u32 = 0x0008_0000;
/// WS_MAXIMIZE。
pub(super) const WS_MAXIMIZE: u32 = 0x0100_0000;
/// WS_MINIMIZEBOX。
pub(super) const WS_MINIMIZEBOX: u32 = 0x0002_0000;
/// WS_MAXIMIZEBOX。
pub(super) const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
/// 枠の幅を決める様式と、枠に関わらない様式 (これら以外の様式の枠は測っていない)。
const KNOWN_STYLES: u32 = WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
/// WS_EX_WINDOWEDGE。
pub const WS_EX_WINDOWEDGE: u32 = 0x0000_0100;
/// WS_EX_CLIENTEDGE。
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
/// WS_EX_TOOLWINDOW (枠の無いポップアップでは作るときのメッセージも長方形も変えない。Windows 実機 guest/toolpopup.golden)。
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
/// 枠の大きさを変えない拡張の様式: WS_EX_ACCEPTFILES・WS_EX_CONTROLPARENT・WS_EX_APPWINDOW (Windows 実機 guest/exbits.golden:
/// AdjustWindowRectEx の長方形も、作った重なるウィンドウの長方形も拡張の様式 0 と同じで、GetWindowLongA はそのまま返す) と
/// WS_EX_TOPMOST (guest/bootdlg.golden の made.win)。
const FRAME_NEUTRAL_EX: u32 = WS_EX_TOPMOST | 0x0000_0010 | 0x0001_0000 | WS_EX_APPWINDOW;
/// WS_EX_APPWINDOW。
const WS_EX_APPWINDOW: u32 = 0x0004_0000;
/// WS_EX_TOPMOST。
pub(super) const WS_EX_TOPMOST: u32 = 0x0000_0008;
/// GetSystemMetrics の番号の続き (`first` から `last`、両端を含む) の値と最後のエラー (`None` は変えない)。
#[derive(Clone, Copy, Debug)]
struct Metric {
    first: i32,
    last: i32,
    value: i32,
    error: Option<WinError>,
}

include!(concat!(env!("OUT_DIR"), "/metrics_table.rs"));

pub(crate) use self::once::get_system_metrics;
pub use self::once::{FirstUse, MetricsOnce, Once, dialog};

/// SM_CYCAPTION。
const CAPTION: i32 = SM_CYCAPTION;
/// SM_CYMENU。
const MENU: i32 = SM_CYMENU;
/// SM_CXEDGE・SM_CYEDGE。
const EDGE: i32 = SM_CXEDGE;
/// SM_CXMINTRACK・SM_CYMINTRACK。
pub const MIN_TRACK: (i32, i32) = (SM_CXMINTRACK, SM_CYMINTRACK);
/// SM_CXMAXTRACK・SM_CYMAXTRACK (既定の画面での値)。
const MAX_TRACK: (i32, i32) = (SM_CXMAXTRACK, SM_CYMAXTRACK);

pub use sake_user32_core::insets::Insets;
pub use sake_user32_core::minmax::track;
use sake_user32_core::insets::{Widths, framed, placed};
use sake_user32_core::styles as style_bits;
pub(crate) use sake_user32_core::styles::{WS_BORDER, WS_CAPTION, WS_DLGFRAME, WS_HSCROLL, WS_THICKFRAME, WS_VISIBLE, WS_VSCROLL};

/// 動いている実行ファイルの枠の太さの決まり方 `era` での、様式 `style`・拡張の様式 `ex_style`・メニューの有無 `menu` の枠の幅 (AdjustWindowRectEx と
/// WM_NCCALCSIZE の既定の処理が使う)。
///
/// # 契約
/// - 拒む: 測っていない様式 (WS_CHILD、スクロールバー、WS_EX_WINDOWEDGE・WS_EX_CLIENTEDGE と枠に関わらない [`FRAME_NEUTRAL_EX`] と、枠の無い様式か [`tool_window`] の WS_EX_TOOLWINDOW 以外の拡張の様式など) は `api` の `End`
/// - 後: 96 DPI で題名つきは [`FrameEra::captioned`] (版 6.0 からは 8、前は 3)、太い枠のみは 7、WS_BORDER は 1、WS_DLGFRAME は 3、どちらも太い枠と合わせれば 8。上には題名とメニューの高さ、WS_EX_CLIENTEDGE なら四辺に SM_CXEDGE を足す。[`FRAME_NEUTRAL_EX`] と枠の無い様式の WS_EX_TOOLWINDOW は幅を変えない @test(sake::guests toolpopup::the_default_host_matches_windows) @test(the_frame_scenario_translated_matches_windows) @test(sake::guests exbits::the_default_host_matches_windows) @test(sake::guests framever400::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
pub fn insets(api: &'static str, era: FrameEra, styles: Styles, menu: bool) -> Result<Insets, End> {
    let Styles { style, ex_style } = styles;
    if style & !KNOWN_STYLES != 0 {
        return Err(unsupported(api, User32Case::UnmeasuredStyleFrame));
    }
    let tool = if style & (WS_CAPTION | WS_THICKFRAME) == 0 { WS_EX_TOOLWINDOW } else { 0 };
    if ex_style & !(WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | FRAME_NEUTRAL_EX | tool) != 0 && !tool_window(Styles { style, ex_style }) && !modal_window(Styles { style, ex_style }) {
        return Err(unsupported(api, User32Case::UnmeasuredExtendedStyleFrame));
    }
    let widths = Widths { border: SM_CXBORDER, dialog: FrameEra::dialog(), captioned: era.captioned(), sizing: FrameEra::sizing(), caption: CAPTION, menu: MENU };
    Ok(Insets { edge: if ex_style & WS_EX_CLIENTEDGE != 0 { EDGE } else { 0 }, ..framed(style, menu, widths) })
}

/// 縁の幅が `border` の、題名の欄のあるウィンドウの枠 (メニューの行は含まない)。
///
/// # 契約
/// - 後: 縁は `border`、上はそれに題名の欄の高さを足したもの @test(sake::guests formedge::the_default_host_matches_windows) @test(sake::guests formedge400::the_default_host_matches_windows) @kani(user_from_point_frame)
#[must_use]
pub const fn captioned_insets(border: i32) -> Insets {
    Insets { border, top: border.saturating_add(CAPTION), edge: 0 }
}

/// 動いている実行ファイルの枠の太さの決まり方。
///
/// # 契約
/// - 拒む: [`FrameEra::of`] の拒む版は `api` の `End`
/// - 後: 実行ファイルの求める Windows の版での決まり方 @test(sake::guests framever400::the_default_host_matches_windows)
/// - 失敗: 何も変えない @kani(user_frame_era_versions)
pub fn era(api: &'static str, core: &sake::win::Core) -> Result<FrameEra, End> {
    FrameEra::of(core.subsystem_version).map_err(|case| unsupported(api, case))
}

/// ウィンドウ `window` の、枠の太さの決まり方 `era` での枠 (メニューは無い)。
///
/// # 契約
/// - 拒む: スクロールバーの様式を除いて [`insets`] の拒む様式は `api` の `End`
/// - 後: スクロールバーの様式を除いた様式の枠の幅 @test(the_frame_scenario_translated_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
pub fn window_insets(api: &'static str, era: FrameEra, window: &Window, role: &crate::Role) -> Result<Insets, End> {
    let style = style_bits::without_bars(window.style);
    let styles = Styles { style, ex_style: window.ex_style };
    let styles = match role {
        crate::Role::Dialog(_) if captioned(style) => template::framing(styles),
        crate::Role::Guest | crate::Role::Derived(_) | crate::Role::Control(_) | crate::Role::Dialog(_) | crate::Role::Screen => styles,
    };
    insets(api, era, styles, false)
}

/// 最小化したウィンドウ `window` の、元に戻したときの枠 (WM_GETMINMAXINFO の中身は、最小化する間も元の枠で決まる。guest/minimize.golden)。
pub(crate) fn restored_insets(api: &'static str, era: FrameEra, window: &Window) -> Result<Insets, End> {
    insets(api, era, Styles { style: style_bits::restored(window.style), ex_style: window.ex_style }, false)
}

/// `addr` の RECT を読み、`insets` の枠だけ広げて書き戻す。
#[flux_rs::spec(fn(&mut Ctx<User>, u32, Insets) -> Result<Reply, End>)]
fn grow(ctx: &mut Ctx<'_, '_, User>, addr: u32, insets: Insets) -> Result<Reply, End> {
    let rect = match ctx.read_or_raise::<Rect>(Va::new(addr))? {
        Ok(rect) => rect,
        Err(reply) => return Ok(reply),
    };
    let at = ctx.at();
    write_rect(ctx, at, addr, insets.window(rect), TRUE)
}

/// `addr` へ長方形 `rect` を書き、`value` を返す。書けなければ `at` の呼び出しの例外。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 書ければ `value`、書けなければ access violation @test(the_frame_scenario_translated_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, At, u32, Rect, u32) -> Result<Reply, End>)]
pub(super) fn write_rect(ctx: &mut Ctx<'_, '_, User>, at: At, addr: u32, rect: Rect, value: u32) -> Result<Reply, End> {
    match abi::write_bytes(ctx.core().process, ctx.env(), Va::new(addr), &rect.bytes()).or_fault()? {
        Ok(()) => Ok(Reply::Return(value)),
        Err(fault) => Ok(Reply::Raise(access_violation(at.eip, fault))),
    }
}

/// # 契約
/// - 拒む: [`insets`] の拒む様式、[`MetricsOnce::first`] の拒むものなら `End`
/// - 後: 長方形をその様式の枠だけ広げて TRUE。最後のエラーは、プロセスで最初の GetSystemMetrics の準備がまだなら済ませて 0 にし、他は変えない。読み書きできなければ access violation @test(sake::guests onceadjustex::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Flags, Bool32, Flags)) -> Result<Reply, End>)]
fn adjust_window_rect_ex(ctx: &mut Ctx<'_, '_, User>, (rect, style, menu, ex_style): (Va, Flags, Bool32, Flags)) -> Result<Reply, End> {
    let at = ctx.at();
    adjust("AdjustWindowRectEx", ctx, at, [rect.get(), style.0, menu.0, ex_style.0])
}

/// # 契約
/// - 拒む: [`insets`] の拒む様式、[`MetricsOnce::first`] の拒むものなら `End`
/// - 後: 拡張の様式を 0 にした AdjustWindowRectEx と同じ。ただしプロセスで最初の GetSystemMetrics の準備がまだなら済ませて、最後のエラーを 0 にする @test(sake::guests onceadjust::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Flags, Bool32)) -> Result<Reply, End>)]
fn adjust_window_rect(ctx: &mut Ctx<'_, '_, User>, (rect, style, menu): (Va, Flags, Bool32)) -> Result<Reply, End> {
    let at = ctx.at();
    adjust("AdjustWindowRect", ctx, at, [rect.get(), style.0, menu.0, 0])
}

/// AdjustWindowRect・AdjustWindowRectEx (`api`) の共通の処理。
///
/// # 契約
/// - 拒む: [`insets`] の拒む様式、[`MetricsOnce::first`] の拒むものなら `End`
/// - 後: プロセスで最初の GetSystemMetrics の準備がまだなら済ませて最後のエラーを 0 にし、長方形をその様式の枠だけ広げて TRUE。読み書きできなければ access violation @test(sake::guests onceadjust::the_default_host_matches_windows)
#[flux_rs::spec(fn(&str, &mut Ctx<User>, At, [u32; 4]) -> Result<Reply, End>)]
fn adjust(api: &'static str, ctx: &mut Ctx<'_, '_, User>, _at: At, [rect, style, menu, ex_style]: [u32; 4]) -> Result<Reply, End> {
    let insets = insets(api, era(api, ctx.core())?, Styles { style, ex_style }, menu != 0)?;
    if ctx.dll_mut().local.metrics.first(api)? {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    grow(ctx, rect, insets)
}

/// `hwnd` の長方形 (`pick` が選ぶ) を `rect` に書く。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: デスクトップは画面の全体を書いて TRUE (guest/desktopwin.golden)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。あれば選んだ長方形を書いて TRUE。書けなければ access violation @test(sake::guests desktopwin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32, fn(&Window) -> Rect) -> Result<Reply, End>)]
fn put_rect(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, rect: u32, pick: fn(&Window) -> Rect) -> Result<Reply, End> {
    if hwnd == desktop::DESKTOP {
        let at = ctx.at();
        return write_rect(ctx, at, rect, desktop::desktop_rect(ctx.dll().desktop.screen()), TRUE);
    }
    let window = match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let picked = pick(window);
    let at = ctx.at();
    write_rect(ctx, at, rect, picked, TRUE)
}

/// 画面の座標のウィンドウの長方形を書いて TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn get_window_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, rect): (Hwnd, Va)) -> Result<Reply, End> {
    put_rect(ctx, hwnd.0, rect.get(), |window| window.window)
}

/// 左上を 0,0 にしたクライアントの長方形を書いて TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn get_client_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, rect): (Hwnd, Va)) -> Result<Reply, End> {
    put_rect(ctx, hwnd.0, rect.get(), |window| {
        // 枠より小さい窓の裏返ったクライアントは、右と下が負 (guest/rebar.golden の created)。
        sake_user32_core::rects::at_origin(window.client())
    })
}

/// 点にクライアントの左上の画面の座標を足して TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない)。読み書きできなければ access violation。
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn client_to_screen(ctx: &mut Ctx<'_, '_, User>, (hwnd, point): (Hwnd, Va)) -> Result<Reply, End> {
    move_point(ctx, hwnd.0, point.get(), Rect::to_screen)
}

/// 点からクライアントの左上の画面の座標を引いて TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない)。読み書きできなければ access violation。
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn screen_to_client(ctx: &mut Ctx<'_, '_, User>, (hwnd, point): (Hwnd, Va)) -> Result<Reply, End> {
    move_point(ctx, hwnd.0, point.get(), Rect::to_client)
}

/// クライアントの左上を原点として点の座標を変換する。
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32, fn(Rect, Point) -> Point) -> Result<Reply, End>)]
fn move_point(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, point: u32, convert: fn(Rect, Point) -> Point) -> Result<Reply, End> {
    let client = match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window.client(),
        Err(reply) => return Ok(reply),
    };
    let [x, y] = match ctx.read_or_raise::<[u32; 2]>(Va::new(point))? {
        Ok(words) => words.map(u32::cast_signed),
        Err(reply) => return Ok(reply),
    };
    let moved = convert(client, Point { x, y });
    write_point(ctx, point, [moved.x, moved.y])
}

/// POINT を書いて TRUE。書けなければ access violation。
#[flux_rs::spec(fn(&mut Ctx<User>, u32, [i32; 2]) -> Result<Reply, End>)]
pub(super) fn write_point(ctx: &mut Ctx<'_, '_, User>, addr: u32, point: [i32; 2]) -> Result<Reply, End> {
    let at = ctx.at();
    let bytes: Vec<u8> = sake::guest::le_bytes(&point);
    match abi::write_bytes(ctx.core().process, ctx.env(), Va::new(addr), &bytes).or_fault()? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(fault) => Ok(Reply::Raise(access_violation(at.eip, fault))),
    }
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: あるウィンドウには作成に渡したメニュー (無ければ 0。子のウィンドウは子の番号。最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests childmenu::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn get_menu(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    match window_or_fail(ctx, hwnd.0, 0)? {
        Ok(_) => Ok(Reply::Return(ctx.dll().window(hwnd.0).map(|window| super::family::menu_field(window.family, ctx.dll().bars.handle(hwnd))).absent(Absent::NotFound, 0))),
        Err(reply) => Ok(reply),
    }
}

/// CW_USEDEFAULT。
const CW_USEDEFAULT: u32 = 0x8000_0000;
/// 重なるウィンドウの作れる様式 (題名の欄・システムメニュー・最小化のボタン・描画だけに効く様式)。
/// 題名の欄・システムメニュー・最小化のボタンのあるポップアップの、WS_POPUP と WS_CLIPCHILDREN の他の様式。
const CAPTIONED_POPUP: u32 = CAPTIONED_POPUP_BODY | WS_CLIPSIBLINGS;
/// 題名の欄・システムメニュー・最小化のボタン (ポップアップの WS_CLIPSIBLINGS を除いた様式)。
pub(super) const CAPTIONED_POPUP_BODY: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
/// 重なるウィンドウの作れる様式。大きさを変える枠と最大化のボタン (WS_OVERLAPPEDWINDOW) も受ける (guest/thickframe.golden)。
const OVERLAPPED_STYLES: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_THICKFRAME | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;

/// 題名の欄があり、親もメニューの行も無い、重なるウィンドウか。
///
/// # 契約
/// - 後: 様式に WS_CAPTION の両方のビットがあって WS_POPUP と WS_CHILD が無く、メニューも無ければ真 @test(sake::guests unitywin::the_default_host_matches_windows)
pub(crate) const fn plainly_captioned(window: &sake_user32_core::window::Window, menu: bool) -> bool {
    captioned(window.style) && window.style & (WS_POPUP | super::family::WS_CHILD) == 0 && !menu
}

/// 題名の欄のある様式か。
///
/// # 契約
/// - 後: WS_CAPTION の二つのビットが共に立っていれば真 @kani(user_captioned_style)
#[must_use]
pub const fn captioned(style: u32) -> bool {
    style & WS_CAPTION == WS_CAPTION
}

/// CreateWindowExA が決める様式と長方形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    /// ウィンドウの様式。
    pub style: u32,
    /// 拡張の様式。
    pub ex_style: u32,
    /// 画面の座標のウィンドウの長方形 (WM_GETMINMAXINFO の前)。
    pub rect: Rect,
    /// 重なるウィンドウか (メニューを持て、IDI_APPLICATION のアイコンで最後のエラーを書き、作った後で大きさを知らせる)。
    pub overlapped: bool,
    /// WM_GETMINMAXINFO を送り、大きさを追う大きさの範囲に収めるか (重なるウィンドウと、大きさを変える枠のポップアップ)。
    pub min_max: bool,
    /// WS_VISIBLE で、作り終えたら見せるか (様式 `style` には WS_VISIBLE を入れず、見せるときに足す)。
    pub visible: bool,
    /// 次に重ねる段 (作れば [`super::input::Desktop`] に置く)。
    pub cascade: Cascade,
}

/// CW_USEDEFAULT の置き場所を決めるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Desk {
    /// 画面と作業の領域 (作業の領域を測っていない画面は `None`)。
    pub area: Option<Area>,
    /// 次に重ねる段。
    pub cascade: Cascade,
}

/// CreateWindowEx に渡された位置と大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Given {
    /// x。
    pub x: u32,
    /// y。
    pub y: u32,
    /// nWidth。
    pub cx: u32,
    /// nHeight。
    pub cy: u32,
}

/// CreateWindowExA の様式 `style`・`ex_style` と位置・大きさ `[x, y, cx, cy]` から決めるもの。
///
/// # 契約
/// - 拒む: 隠れたポップアップ ([`popup_frame`] の受ける様式) と [`visible_popup`] の見えるポップアップと、題名の欄のある隠れた重なるウィンドウ以外の様式、重なるウィンドウの WS_EX_WINDOWEDGE [`FRAME_NEUTRAL_EX`]・[`tool_window`]・[`modal_window`] 以外の拡張の様式、四つの全てでないポップアップの CW_USEDEFAULT、作業の領域を測っていない画面の重なるウィンドウの CW_USEDEFAULT は `End`
/// - 後: ポップアップは WS_CLIPSIBLINGS を足し、拡張の様式 (渡したものは残す。guest/bgiwin.golden) と WM_GETMINMAXINFO を送るかは [`popup_frame`]。長方形はそのままで、四つとも CW_USEDEFAULT なら左上 (0, 0) と大きさ 0 @test(sake::guests popdefault::the_default_host_matches_windows)。WS_VISIBLE は様式から除いて `visible` にする @test(sake::guests createvis::the_default_host_matches_windows)。重なるウィンドウは WS_CLIPSIBLINGS と WS_EX_WINDOWEDGE を足し (渡した拡張の様式は残す。guest/exbits.golden)、CW_USEDEFAULT は [`Cascade::place`] で決めて WM_GETMINMAXINFO を送る @test(sake::guests cwdefault::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
pub fn placement(api: &'static str, styles: Styles, Given { x, y, cx, cy }: Given, desk: Desk) -> Result<Placement, End> {
    let Styles { style, ex_style } = styles;
    let overlapped = style & WS_POPUP == 0;
    // 重なるウィンドウの枠に関わらない拡張の様式だけを測った (guest/exbits.golden)。ポップアップのものは [`popup_frame`] が見る。WS_EX_WINDOWEDGE は渡さなくても足される (guest/otherwin.golden)。
    if ex_style & !(FRAME_NEUTRAL_EX | WS_EX_WINDOWEDGE) != 0 && overlapped && !tool_window(Styles { style, ex_style }) && !modal_window(Styles { style, ex_style }) {
        return Err(unsupported(api, User32Case::ExtendedStyle));
    }
    let (style, ex_style, (left, top), (cx, cy), cascade) = if overlapped {
        let style = overlapped_style(style).ok_or(unsupported(api, User32Case::OtherOverlappedStyle))?;
        let asked = Asked { corner: Corner { left: x.cast_signed(), top: y.cast_signed() }, size: Extent { width: cx.cast_signed(), height: cy.cast_signed() } };
        let (asked, cascade) = if [x, y, cx].contains(&CW_USEDEFAULT) || cy == CW_USEDEFAULT {
            let area = desk.area.ok_or(unsupported(api, User32Case::UnmeasuredWorkArea))?;
            desk.cascade.place(area, asked)
        } else {
            (asked, desk.cascade)
        };
        let origin = (asked.corner.left, asked.corner.top);
        let size = (asked.size.width.cast_unsigned(), asked.size.height.cast_unsigned());
        (style | WS_CLIPSIBLINGS, WS_EX_WINDOWEDGE | ex_style, origin, size, cascade)
    } else {
        // 実機で測った様式: 枠の無いポップアップと、題名の欄・システムメニュー・最小化のボタンのあるポップアップ (Delphi の
        // TApplication の WS_CLIPSIBLINGS 付きと、guest/popdefault.golden の WS_CLIPSIBLINGS 無し)。どちらも WS_CLIPSIBLINGS を
        // 足し (guest/popdefault.golden の style)、題名の欄があれば WS_EX_WINDOWEDGE を足す (guest/delphiapp.golden)。
        // 最大化のボタン・大きさを変える枠を足したもの (guest/popsized.golden の maximizable・thick) も同じく WS_EX_WINDOWEDGE を
        // 足し、大きさを変える枠のあるものだけが WM_GETMINMAXINFO を受ける。
        // WS_VISIBLE は、題名の欄・システムメニュー・最小化のボタンのある大きさの無いポップアップだけを測った (Delphi の
        // TApplication、guest/createvis.golden: 作る列の後に ShowWindow(SW_SHOW) と同じ列を送る)。
        let visible = style & WS_VISIBLE != 0;
        let style = style_bits::hidden(style);
        let (ex_style, min_max) = popup_frame(style, ex_style).map_err(|case| unsupported(api, case))?;
        let (origin, size) = popup_default([x, y, cx, cy]).ok_or(unsupported(api, User32Case::PopupDefaultPosition))?;
        if visible && visible_popup(style, Size { width: size.0, height: size.1 }).is_none() {
            return Err(unsupported(api, User32Case::UnmeasuredVisiblePopup));
        }
        let rect = placed(Point { x: origin.0, y: origin.1 }, Size { width: size.0.cast_signed(), height: size.1.cast_signed() });
        return Ok(Placement { style: style | WS_CLIPSIBLINGS, ex_style, rect, overlapped, min_max, visible, cascade: desk.cascade });
    };
    let rect = placed(Point { x: left, y: top }, Size { width: cx.cast_signed(), height: cy.cast_signed() });
    Ok(Placement { style, ex_style, rect, overlapped, min_max: true, visible: false, cascade })
}

/// ポップアップの位置と大きさ `[x, y, cx, cy]` の、CW_USEDEFAULT を除いた左上と大きさ。
///
/// # 契約
/// - 拒む: CW_USEDEFAULT が四つの全てでも、どれでもないのでもなければ (Windows で測っていない) `None`
/// - 後: 四つとも CW_USEDEFAULT なら左上 (0, 0) と大きさ 0 (guest/popdefault.golden の window)。どれでもなければ渡した値 @test(sake::guests popdefault::the_default_host_matches_windows) @kani(user_popup_default_placement)
#[must_use]
pub fn popup_default(given: [u32; 4]) -> Option<((i32, i32), (u32, u32))> {
    let defaults = given.iter().filter(|value| **value == CW_USEDEFAULT).count();
    let [x, y, cx, cy] = given;
    match defaults {
        0 => Some(((x.cast_signed(), y.cast_signed()), (cx, cy))),
        4 => Some(((0, 0), (0, 0))),
        _ => None,
    }
}

pub(super) mod bars;
mod era;
pub use self::era::{Borders, FrameEra};
mod once;
mod screen;
pub use self::screen::{min_max, tracked};
pub(crate) use self::screen::{measured_metric, on_screen};
mod tool;
pub use self::tool::{modal_window, tool_window};
mod styles;
pub(crate) use self::styles::popup_frame;
pub use self::styles::{VisiblePopup, is_captioned_popup, overlapped_style, visible_popup};

//! 枠つきのウィンドウの大きさ: GetSystemMetrics・AdjustWindowRectEx・AdjustWindowRect・GetWindowRect・
//! GetClientRect・ClientToScreen・ScreenToClient・GetMenu と、枠の幅 ([`insets`])・WM_GETMINMAXINFO の初めの値 ([`min_max`])。
//!
//! 96 DPI の Windows 実機で、題名の欄のある枠は左右と下が 8、上が 8 + 題名の欄の 23。
//! WS_THICKFRAME だけの枠は 7。点の移動と枠の拡張は 32 ビットで回る。

use sake_geom::Size;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::args::Hwnd;
use crate::User;
use sake::win::abi::{self, Guest};
use super::{Point, Rect, Window};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, At, unsupported};
use crate::desktop;
use sake_user32_core::cascade::{Area, Asked, Cascade, Corner, Extent};
use sake_user32_core::template::{self, Styles};
use sake::win::{Reply, access_violation};

/// 枠の大きさの関数。
pub static APIS: [Api; 8] = [
    row!(User32, "GetSystemMetrics", pure(metrics) sysmetrics::get_system_metrics, FirstUse::Metrics, loads Metrics),
    row!(User32, "AdjustWindowRectEx", pure(adjusting) adjust::adjust_window_rect_ex, FirstUse::CALLED),
    row!(User32, "AdjustWindowRect", narrow pure(adjusting) adjust::adjust_window_rect, FirstUse::CALLED),
    row!(User32, "GetWindowRect", pure(rects) windowrects::get_window_rect, FirstUse::BOTH),
    row!(User32, "GetClientRect", pure(rects) windowrects::get_client_rect, crate::frame::FirstUse::SIZED),
    row!(User32, "ClientToScreen", pure(rects) windowrects::client_to_screen),
    row!(User32, "ScreenToClient", pure(rects) windowrects::screen_to_client),
    row!(User32, "GetMenu", pure(rects) windowrects::get_menu, crate::frame::FirstUse::SIZED),
];

pub(super) use sake_user32_core::styles::{WS_CLIPCHILDREN, WS_CLIPSIBLINGS};
pub(super) use sake_user32_core::styles::WS_MAXIMIZE;
pub use sake_user32_core::winframe::WS_EX_WINDOWEDGE;
pub(super) use sake_user32_core::winframe::WS_EX_TOPMOST;
use sake_user32_core::winframe::{FRAME_NEUTRAL_EX, Frames, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, window_frame};
use sake_user32_core::sysmetrics::{self, SM_CXBORDER, SM_CXEDGE, SM_CXMAXTRACK, SM_CXMINTRACK, SM_CXVSCROLL, SM_CYCAPTION, SM_CYHSCROLL, SM_CYMAXTRACK, SM_CYMENU, SM_CYMINTRACK};
pub use sake_user32_core::spi::Once;
pub use sake_user32_core::sysmetrics::{FirstUse, FrameEra, MetricsOnce};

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
use sake::win::step::Guest as Caller;
use sake_user32_core::stray::Strays;
use sake_user32_core::windowrects;
use sake_user32_core::insets::{Widths, placed};
use sake_user32_core::winframe::calls as adjust;
use sake_user32_core::styles as style_bits;
pub use sake_user32_core::styles::{WS_POPUP, is_captioned_popup};
pub(super) use sake_user32_core::styles::{CAPTIONED_POPUP_BODY, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_SYSMENU};
pub(crate) use sake_user32_core::styles::{WS_BORDER, WS_CAPTION, WS_DLGFRAME, WS_HSCROLL, WS_THICKFRAME, WS_VISIBLE, WS_VSCROLL};

/// 動いている実行ファイルの枠の太さの決まり方 `era` での、様式 `style`・拡張の様式 `ex_style`・メニューの有無 `menu` の枠の幅 (AdjustWindowRectEx と
/// WM_NCCALCSIZE の既定の処理が使う)。
///
/// # 契約
/// - 拒む: 測っていない様式 (WS_CHILD、スクロールバー、WS_EX_WINDOWEDGE・WS_EX_CLIENTEDGE と枠に関わらない [`FRAME_NEUTRAL_EX`] と、枠の無い様式か [`tool_window`] の WS_EX_TOOLWINDOW 以外の拡張の様式など) は `api` の `End`
/// - 後: 96 DPI で題名つきは [`FrameEra::captioned`] (版 6.0 からは 8、前は 3)、太い枠のみは 7、WS_BORDER は 1、WS_DLGFRAME は 3、どちらも太い枠と合わせれば 8。上には題名とメニューの高さ、WS_EX_CLIENTEDGE なら四辺に SM_CXEDGE を足す。[`FRAME_NEUTRAL_EX`] と枠の無い様式の WS_EX_TOOLWINDOW は幅を変えない @test(sake::guests toolpopup::the_default_host_matches_windows) @test(sake::translated guest::frame::the_translated_run_matches_windows) @test(sake::guests exbits::the_default_host_matches_windows) @test(sake::guests framever400::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::translated guest::frame::the_translated_run_matches_windows)
pub fn insets(api: &'static str, era: FrameEra, styles: Styles, menu: bool) -> Result<Insets, End> {
    window_frame(frames(era), styles, menu).map_err(|case| unsupported(api, case))
}

/// 枠の太さの決まり方 `era` での枠の幅の数値。
///
/// # 契約
/// - 後: 題名の欄・メニュー・縁の高さと幅は GetSystemMetrics の値 @test(sake::guests framever400::the_default_host_matches_windows)
const fn frames(era: FrameEra) -> Frames {
    let widths = Widths { border: SM_CXBORDER, dialog: FrameEra::dialog(), captioned: era.captioned(), sizing: FrameEra::sizing(), caption: CAPTION, menu: MENU };
    Frames { widths, edge: EDGE }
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
/// - 後: [`style_bits::framing`] の様式の枠の幅 @test(sake::translated guest::frame::the_translated_run_matches_windows)
/// - 失敗: 何も変えない @test(sake::translated guest::frame::the_translated_run_matches_windows)
pub fn window_insets(api: &'static str, era: FrameEra, window: &Window, role: &crate::Role) -> Result<Insets, End> {
    let style = style_bits::framing(window.style);
    let styles = Styles { style, ex_style: window.ex_style };
    let styles = match role {
        crate::Role::Dialog(_) => if captioned(style) { template::framing(styles) } else { template::unframed(styles) },
        crate::Role::Guest | crate::Role::Derived(_) | crate::Role::Control(_) | crate::Role::Screen => styles,
    };
    insets(api, era, styles, false)
}

/// 最小化したウィンドウ `window` の、元に戻したときの枠 (WM_GETMINMAXINFO の中身は、最小化する間も元の枠で決まる。guest/minimize.golden)。
pub(crate) fn restored_insets(api: &'static str, era: FrameEra, window: &Window) -> Result<Insets, End> {
    insets(api, era, Styles { style: style_bits::restored(window.style), ex_style: window.ex_style }, false)
}

/// `addr` へ長方形 `rect` を書き、`value` を返す。書けなければ `at` の呼び出しの例外。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 書ければ `value`、書けなければ access violation @test(sake::translated guest::frame::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, At, u32, Rect, u32) -> Result<Reply, End>)]
pub(super) fn write_rect(ctx: &mut Ctx<'_, '_, User>, at: At, addr: u32, rect: Rect, value: u32) -> Result<Reply, End> {
    match abi::write_bytes(ctx.core().process, ctx.env(), Va::new(addr), &rect.bytes()).or_fault()? {
        Ok(()) => Ok(Reply::Return(value)),
        Err(fault) => Ok(Reply::Raise(access_violation(at.eip, fault))),
    }
}

/// GetSystemMetrics の借りる状態。
pub(crate) fn metrics<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> sysmetrics::View<'a> {
    let screen = screen::size(ctx.dll().desktop.screen());
    let era = FrameEra::of(ctx.core().subsystem_version);
    sysmetrics::View { once: &mut ctx.dll_mut().local.metrics, screen, era }
}

/// AdjustWindowRect と AdjustWindowRectEx の借りる状態。
fn adjusting<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> adjust::View<'a> {
    let process = ctx.process();
    let frames = FrameEra::of(ctx.core().subsystem_version).map(frames);
    let (user, _, _, env) = ctx.layers();
    adjust::View { once: &mut user.local.metrics, frames, guest: Caller::new(env, process) }
}

fn rects<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> windowrects::View<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    let screen = desktop::desktop_rect(user.desktop.screen());
    windowrects::View { windows: &user.windows, strays, desktop: Hwnd(desktop::DESKTOP), screen, menus: &user.bars, guest: Caller::new(env, process) }
}

/// CW_USEDEFAULT。
const CW_USEDEFAULT: u32 = 0x8000_0000;
/// 重なるウィンドウの作れる様式 (題名の欄・システムメニュー・最小化のボタン・描画だけに効く様式)。
/// 重なるウィンドウの作れる様式。大きさを変える枠と最大化のボタン (WS_OVERLAPPEDWINDOW) も受ける (guest/thickframe.golden)。
const OVERLAPPED_STYLES: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_THICKFRAME | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;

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
/// - 失敗: 何も変えない @test(sake::translated guest::frame::the_translated_run_matches_windows)
pub fn placement(api: &'static str, styles: Styles, Given { x, y, cx, cy }: Given, desk: Desk) -> Result<Placement, End> {
    let Styles { style, ex_style } = styles;
    let overlapped = style & WS_POPUP == 0;
    // 重なるウィンドウの枠に関わらない拡張の様式だけを測った (guest/exbits.golden)。ポップアップのものは [`popup_frame`] が見る。WS_EX_WINDOWEDGE は渡さなくても足される (guest/otherwin.golden)。
    if ex_style & !(FRAME_NEUTRAL_EX | WS_EX_WINDOWEDGE | WS_EX_TOOLWINDOW) != 0 && overlapped && !tool_window(Styles { style, ex_style }) && !modal_window(Styles { style, ex_style }) {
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
#[cfg(kani)]
mod proofs;
mod screen;
pub use self::screen::{min_max, tracked};
pub(crate) use self::screen::{measured_metric, min_max_within};
pub use sake_user32_core::winframe::{modal_window, tool_window};
mod styles;
pub(crate) use self::styles::popup_frame;
pub use self::styles::{VisiblePopup, overlapped_style, visible_popup};
#[cfg(test)]
mod tests;

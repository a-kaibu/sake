//! 枠つきのウィンドウの大きさ: GetSystemMetrics・AdjustWindowRectEx・AdjustWindowRect・GetWindowRect・
//! GetClientRect・ClientToScreen・ScreenToClient・GetMenu と、枠の幅 ([`insets`])・WM_GETMINMAXINFO の初めの値 ([`min_max`])。
//!
//! 96 DPI の Windows 実機で、題名の欄のある枠は左右と下が 8、上が 8 + 題名の欄の 23。
//! WS_THICKFRAME だけの枠は 7。点の移動と枠の拡張は 32 ビットで回る。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use super::api::window_or_fail;
use super::input::SCREEN;
use super::{Point, Rect, Window};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, TRUE, api, unsupported};
use crate::win::user32::desktop;
use crate::win::error::WinError;
use crate::win::{Reply, access_violation};

/// 枠の大きさの関数。
pub static APIS: [Api; 8] = [
    api!(User32, "GetSystemMetrics", get_system_metrics, crate::win::api::FirstUse::Metrics),
    api!(User32, "AdjustWindowRectEx", adjust_window_rect_ex, crate::win::api::FirstUse::CALLED),
    api!(User32, "AdjustWindowRect", adjust_window_rect, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetWindowRect", get_window_rect, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetClientRect", get_client_rect),
    api!(User32, "ClientToScreen", client_to_screen),
    api!(User32, "ScreenToClient", screen_to_client),
    api!(User32, "GetMenu", get_menu),
];

/// WS_POPUP。
pub const WS_POPUP: u32 = 0x8000_0000;
/// WS_VISIBLE。
pub(in crate::win::user32) const WS_VISIBLE: u32 = 0x1000_0000;
/// WS_CLIPSIBLINGS。
pub(super) const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
/// WS_CLIPCHILDREN。
pub(super) const WS_CLIPCHILDREN: u32 = 0x0200_0000;
/// WS_BORDER。
const WS_BORDER: u32 = 0x0080_0000;
/// WS_DLGFRAME。
const WS_DLGFRAME: u32 = 0x0040_0000;
/// WS_CAPTION。
pub(super) const WS_CAPTION: u32 = WS_BORDER | WS_DLGFRAME;
/// WS_SYSMENU。
pub(super) const WS_SYSMENU: u32 = 0x0008_0000;
/// WS_THICKFRAME。
pub(super) const WS_THICKFRAME: u32 = 0x0004_0000;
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
/// 枠の大きさを変えない拡張の様式: WS_EX_ACCEPTFILES・WS_EX_CONTROLPARENT・WS_EX_APPWINDOW (Windows 実機 guest/exbits.golden:
/// AdjustWindowRectEx の長方形も、作った重なるウィンドウの長方形も拡張の様式 0 と同じで、GetWindowLongA はそのまま返す)。
const FRAME_NEUTRAL_EX: u32 = 0x0000_0010 | 0x0001_0000 | 0x0004_0000;
/// WS_EX_TOOLWINDOW。
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
/// 最小化・最大化のボタンも大きさを変える枠も無い、題名の欄のある重なる道具のウィンドウ (guest/ownedtool.golden の form) の様式。
const TOOL_STYLES: u32 = WS_CAPTION | WS_SYSMENU | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;

/// 測った道具のウィンドウか。
///
/// 様式 `style` が題名の欄・システムメニュー (と WS_CLIPSIBLINGS・WS_CLIPCHILDREN) だけで、拡張の様式
/// `ex_style` が WS_EX_TOOLWINDOW (と作ると足される WS_EX_WINDOWEDGE) だけ。枠は題名の欄のある重なるウィンドウと同じで、
/// WM_NCACTIVATE の既定の処理はアイコンを尋ねない (guest/ownedtool.golden)。
///
/// # 契約
/// - 後: 上の答え @test(sake::guests ownedtool::the_default_host_matches_windows) @kani(user_tool_window)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32) -> bool)]
pub const fn tool_window(style: u32, ex_style: u32) -> bool {
    ex_style & !WS_EX_WINDOWEDGE == WS_EX_TOOLWINDOW && style & !(TOOL_STYLES | WS_VISIBLE) == 0 && style & WS_CAPTION == WS_CAPTION && style & WS_SYSMENU != 0
}

/// GetSystemMetrics の番号の続き (`first` から `last`、両端を含む) の値と最後のエラー (`None` は変えない)。
#[derive(Clone, Copy, Debug)]
struct Metric {
    first: i32,
    last: i32,
    value: i32,
    error: Option<WinError>,
}

include!(concat!(env!("OUT_DIR"), "/metrics_table.rs"));

use self::once::get_system_metrics;
pub use self::once::{MetricsOnce, Once, dialog};

/// SM_CXFRAME・SM_CYFRAME。
const FRAME: i32 = SM_CXFRAME;
/// SM_CXPADDEDBORDER。
const PADDED_BORDER: i32 = SM_CXPADDEDBORDER;
/// SM_CYCAPTION。
const CAPTION: i32 = SM_CYCAPTION;
/// SM_CYMENU。
const MENU: i32 = SM_CYMENU;
/// SM_CXEDGE・SM_CYEDGE。
const EDGE: i32 = SM_CXEDGE;
/// SM_CXMINTRACK・SM_CYMINTRACK。
pub const MIN_TRACK: (i32, i32) = (SM_CXMINTRACK, SM_CYMINTRACK);
/// SM_CXMAXTRACK・SM_CYMAXTRACK。
const MAX_TRACK: (i32, i32) = (SM_CXMAXTRACK, SM_CYMAXTRACK);

/// ウィンドウの長方形からクライアントの長方形への、四辺の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Insets {
    /// 左右と下の枠。
    pub border: i32,
    /// 上の枠 (枠と題名の欄とメニュー)。
    pub top: i32,
}

impl Insets {
    /// `rect` (ウィンドウの長方形) の内側のクライアントの長方形。
    ///
    /// # 契約
    /// - 後: 左・右・下を `border`、上を `top` だけ縮めた長方形 (32 ビットで回る)。その後で右を左より、下を上より
    ///   小さくせず左・上に揃える (実機の大きさ 0x0 のウィンドウ、guest/delphiapp.golden) @test(the_frame_scenario_translated_matches_windows) @test(the_delphiapp_scenario_translated_matches_windows)
    #[must_use]
    pub fn client(self, rect: Rect) -> Rect {
        let left = rect.left.wrapping_add(self.border);
        let top = rect.top.wrapping_add(self.top);
        Rect { left, top, right: rect.right.wrapping_sub(self.border).max(left), bottom: rect.bottom.wrapping_sub(self.border).max(top) }
    }

    /// `rect` (クライアントの長方形) を囲むウィンドウの長方形。
    ///
    /// # 契約
    /// - 後: 枠の幅だけ外へ広げた長方形 (32 ビットで回る) @test(the_frame_scenario_translated_matches_windows)
    #[must_use]
    pub const fn window(self, rect: Rect) -> Rect {
        Rect {
            left: rect.left.wrapping_sub(self.border),
            top: rect.top.wrapping_sub(self.top),
            right: rect.right.wrapping_add(self.border),
            bottom: rect.bottom.wrapping_add(self.border),
        }
    }
}

/// 様式 `style`・拡張の様式 `ex_style`・メニューの有無 `menu` の枠の幅 (AdjustWindowRectEx と
/// WM_NCCALCSIZE の既定の処理が使う)。
///
/// # 契約
/// - 拒む: 測っていない様式 (WS_CHILD、スクロールバー、WS_EX_WINDOWEDGE・WS_EX_CLIENTEDGE と枠に関わらない [`FRAME_NEUTRAL_EX`] 以外の、[`tool_window`] でない拡張の様式など) は `api` の `End`
/// - 後: 96 DPI で題名つきは 8、太い枠のみは 7、WS_BORDER は 1、WS_DLGFRAME は 3、どちらも太い枠と合わせれば 8。上には題名とメニューの高さ、WS_EX_CLIENTEDGE なら四辺に SM_CXEDGE を足す。[`FRAME_NEUTRAL_EX`] は幅を変えない @test(the_frame_scenario_translated_matches_windows) @test(sake::guests exbits::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&str, u32, u32, bool) -> Result<Insets, End>)]
pub fn insets(api: &'static str, style: u32, ex_style: u32, menu: bool) -> Result<Insets, End> {
    if style & !KNOWN_STYLES != 0 {
        return Err(unsupported(api, User32Case::UnmeasuredStyleFrame));
    }
    if ex_style & !(WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | FRAME_NEUTRAL_EX) != 0 && !tool_window(style, ex_style) {
        return Err(unsupported(api, User32Case::UnmeasuredExtendedStyleFrame));
    }
    let edges = style & WS_CAPTION;
    let full = FRAME.saturating_add(PADDED_BORDER);
    let mut border = match (edges, style & WS_THICKFRAME != 0) {
        (0, false) => 0,
        (0, true) => full.saturating_sub(SM_CXBORDER),
        (WS_BORDER, false) => SM_CXBORDER,
        (WS_DLGFRAME, false) => SM_CXFIXEDFRAME,
        _ => full,
    };
    let mut top = border;
    if edges == WS_CAPTION {
        top = top.saturating_add(CAPTION);
    }
    if menu {
        top = top.saturating_add(MENU);
    }
    if ex_style & WS_EX_CLIENTEDGE != 0 {
        border = border.saturating_add(EDGE);
        top = top.saturating_add(EDGE);
    }
    Ok(Insets { border, top })
}

/// ウィンドウ `window` の枠 (メニューは無い)。
///
/// # 契約
/// - 拒む: [`insets`] の拒む様式は `api` の `End`
/// - 後: その様式の枠の幅 @test(the_frame_scenario_translated_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
pub fn window_insets(api: &'static str, window: &Window) -> Result<Insets, End> {
    insets(api, window.style, window.ex_style, false)
}

/// WM_GETMINMAXINFO に入れて渡す初めの値 (MINMAXINFO の 40 バイト)。
///
/// # 契約
/// - 後: ptReserved は 0、ptMaxSize は画面を枠の幅だけ四方に広げた大きさ、ptMaxPosition は枠の幅の負、ptMinTrackSize・ptMaxTrackSize は SM_CXMINTRACK・SM_CXMAXTRACK の組 @test(the_frame_scenario_translated_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(Insets) -> Vec<u8>)]
pub fn min_max(insets: Insets) -> Vec<u8> {
    let border = insets.border;
    let words = [
        0,
        0,
        SCREEN.x.saturating_add(border.saturating_mul(2)),
        SCREEN.y.saturating_add(border.saturating_mul(2)),
        border.saturating_neg(),
        border.saturating_neg(),
        MIN_TRACK.0,
        MIN_TRACK.1,
        MAX_TRACK.0,
        MAX_TRACK.1,
    ];
    crate::guest::le_bytes(&words)
}

/// `addr` の RECT を読み、`insets` の枠だけ広げて書き戻す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 読み書きできれば広げた長方形を書いて TRUE。できなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 準備を済ませた後で、最後のエラーを書くか長方形を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn adjust_window_rect_ex(ctx: &mut Ctx<'_, '_, User>, (rect, style, menu, ex_style): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    adjust("AdjustWindowRectEx", ctx, at, [rect, style, menu, ex_style])
}

/// # 契約
/// - 拒む: [`insets`] の拒む様式、[`MetricsOnce::first`] の拒むものなら `End`
/// - 後: 拡張の様式を 0 にした AdjustWindowRectEx と同じ。ただしプロセスで最初の GetSystemMetrics の準備がまだなら済ませて、最後のエラーを 0 にする @test(sake::guests onceadjust::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 準備を済ませた後で、最後のエラーを書くか長方形を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn adjust_window_rect(ctx: &mut Ctx<'_, '_, User>, (rect, style, menu): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    adjust("AdjustWindowRect", ctx, at, [rect, style, menu, 0])
}

/// AdjustWindowRect・AdjustWindowRectEx (`api`) の共通の処理。
///
/// # 契約
/// - 拒む: [`insets`] の拒む様式、[`MetricsOnce::first`] の拒むものなら `End`
/// - 後: プロセスで最初の GetSystemMetrics の準備がまだなら済ませて最後のエラーを 0 にし、長方形をその様式の枠だけ広げて TRUE。読み書きできなければ access violation @test(sake::guests onceadjust::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 準備を済ませた後で、最後のエラーを書くか長方形を書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&str, &mut Ctx<User>, At, [u32; 4]) -> Result<Reply, End>)]
fn adjust(api: &'static str, ctx: &mut Ctx<'_, '_, User>, _at: At, [rect, style, menu, ex_style]: [u32; 4]) -> Result<Reply, End> {
    let insets = insets(api, style, ex_style, menu != 0)?;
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか長方形を書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32, fn(&Window) -> Rect) -> Result<Reply, End>)]
fn put_rect(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, rect: u32, pick: fn(&Window) -> Rect) -> Result<Reply, End> {
    if hwnd == desktop::DESKTOP {
        let at = ctx.at();
        return write_rect(ctx, at, rect, desktop::desktop_rect(), TRUE);
    }
    let window = match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let picked = pick(window);
    let at = ctx.at();
    write_rect(ctx, at, rect, picked, TRUE)
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 画面の座標のウィンドウの長方形を書いて TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_window_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, rect): (u32, u32)) -> Result<Reply, End> {
    put_rect(ctx, hwnd, rect, |window| window.window)
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 左上を 0,0 にしたクライアントの長方形を書いて TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_client_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, rect): (u32, u32)) -> Result<Reply, End> {
    put_rect(ctx, hwnd, rect, |window| {
        let (width, height) = window.client.size();
        Rect { left: 0, top: 0, right: width.cast_signed(), bottom: height.cast_signed() }
    })
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 点にクライアントの左上の画面の座標を足して TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない)。読み書きできなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn client_to_screen(ctx: &mut Ctx<'_, '_, User>, (hwnd, point): (u32, u32)) -> Result<Reply, End> {
    move_point(ctx, hwnd, point, Rect::to_screen)
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 点からクライアントの左上の画面の座標を引いて TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない)。読み書きできなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn screen_to_client(ctx: &mut Ctx<'_, '_, User>, (hwnd, point): (u32, u32)) -> Result<Reply, End> {
    move_point(ctx, hwnd, point, Rect::to_client)
}

/// クライアントの左上を原点として点の座標を変換する。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 点を動かして TRUE (32 ビットで回る)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない)。読み書きできなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32, fn(Rect, Point) -> Point) -> Result<Reply, End>)]
fn move_point(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, point: u32, convert: fn(Rect, Point) -> Point) -> Result<Reply, End> {
    let client = match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window.client,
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
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: `addr` へ x と y を書いて TRUE。書けなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, [i32; 2]) -> Result<Reply, End>)]
pub(super) fn write_point(ctx: &mut Ctx<'_, '_, User>, addr: u32, point: [i32; 2]) -> Result<Reply, End> {
    let at = ctx.at();
    let bytes: Vec<u8> = crate::guest::le_bytes(&point);
    match abi::write_bytes(ctx.core().process, ctx.env(), Va::new(addr), &bytes).or_fault()? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(fault) => Ok(Reply::Raise(access_violation(at.eip, fault))),
    }
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: あるウィンドウには作成に渡したメニュー (無ければ 0。子のウィンドウは子の番号。最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests childmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_menu(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    match window_or_fail(ctx, hwnd, 0)? {
        Ok(_) => Ok(Reply::Return(ctx.dll().window(hwnd).map_or(0, |window| super::family::menu_field(window.family, window.menu.as_ref().map(|menu| menu.handle))))),
        Err(reply) => Ok(reply),
    }
}

/// CW_USEDEFAULT。
const CW_USEDEFAULT: u32 = 0x8000_0000;
/// CW_USEDEFAULT の重なるウィンドウの位置 (Windows 実機は重ねる位置を他のプロセスのウィンドウからも
/// 決めるので、ゲストは画面の中かだけを比べる)。
const DEFAULT_POSITION: (i32, i32) = (26, 26);
/// 重なるウィンドウの作れる様式 (題名の欄・システムメニュー・最小化のボタン・描画だけに効く様式)。
/// 題名の欄・システムメニュー・最小化のボタンのあるポップアップの、WS_POPUP と WS_CLIPCHILDREN の他の様式。
const CAPTIONED_POPUP: u32 = CAPTIONED_POPUP_BODY | WS_CLIPSIBLINGS;
/// 題名の欄・システムメニュー・最小化のボタン (ポップアップの WS_CLIPSIBLINGS を除いた様式)。
const CAPTIONED_POPUP_BODY: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
/// 重なるウィンドウの作れる様式。大きさを変える枠と最大化のボタン (WS_OVERLAPPEDWINDOW) も受ける (guest/thickframe.golden)。
const OVERLAPPED_STYLES: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_THICKFRAME | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;

/// 題名の欄のある様式か。
///
/// # 契約
/// - 後: WS_CAPTION の二つのビットが共に立っていれば真 @kani(user_captioned_style)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> bool)]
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
}

/// CreateWindowExA の様式 `style`・`ex_style` と位置・大きさ `[x, y, cx, cy]` から決めるもの。
///
/// # 契約
/// - 拒む: 隠れたポップアップ ([`popup_frame`] の受ける様式) と [`visible_popup_measured`] の見えるポップアップと、題名の欄のある隠れた重なるウィンドウ以外の様式、重なるウィンドウの [`FRAME_NEUTRAL_EX`] と [`tool_window`] 以外の拡張の様式、四つの全てでないポップアップの CW_USEDEFAULT、重なるウィンドウの位置の片方だけか大きさの CW_USEDEFAULT は `End`
/// - 後: ポップアップは WS_CLIPSIBLINGS を足し、拡張の様式と WM_GETMINMAXINFO を送るかは [`popup_frame`]。長方形はそのままで、四つとも CW_USEDEFAULT なら左上 (0, 0) と大きさ 0 @test(sake::guests popdefault::the_default_host_matches_windows)。WS_VISIBLE は様式から除いて `visible` にする @test(sake::guests createvis::the_default_host_matches_windows)。重なるウィンドウは WS_CLIPSIBLINGS と WS_EX_WINDOWEDGE を足し (渡した拡張の様式は残す。guest/exbits.golden)、CW_USEDEFAULT の位置を決まった位置にして WM_GETMINMAXINFO を送る @test(the_frame_scenario_translated_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u32, [u32; 4]) -> Result<Placement, End>)]
pub fn placement(style: u32, ex_style: u32, [x, y, cx, cy]: [u32; 4]) -> Result<Placement, End> {
    const API: &str = "CreateWindowExA";
    let overlapped = style & WS_POPUP == 0;
    // 重なるウィンドウの枠に関わらない拡張の様式だけを測った (guest/exbits.golden)。
    if (ex_style & !FRAME_NEUTRAL_EX != 0 && !tool_window(style, ex_style)) || (ex_style != 0 && !overlapped) {
        return Err(unsupported(API, User32Case::ExtendedStyle));
    }
    let (style, ex_style, (left, top), (cx, cy)) = if overlapped {
        if [cx, cy].contains(&CW_USEDEFAULT) {
            return Err(unsupported(API, User32Case::DefaultSize));
        }
        let style = overlapped_style(style).ok_or(unsupported(API, User32Case::OtherOverlappedStyle))?;
        let origin = match (x == CW_USEDEFAULT, y == CW_USEDEFAULT) {
            (true, true) => DEFAULT_POSITION,
            (false, false) => (x.cast_signed(), y.cast_signed()),
            (true, false) | (false, true) => return Err(unsupported(API, User32Case::DefaultOnlyOneCoordinate)),
        };
        (style | WS_CLIPSIBLINGS, WS_EX_WINDOWEDGE | ex_style, origin, (cx, cy))
    } else {
        // 実機で測った様式: 枠の無いポップアップと、題名の欄・システムメニュー・最小化のボタンのあるポップアップ (Delphi の
        // TApplication の WS_CLIPSIBLINGS 付きと、guest/popdefault.golden の WS_CLIPSIBLINGS 無し)。どちらも WS_CLIPSIBLINGS を
        // 足し (guest/popdefault.golden の style)、題名の欄があれば WS_EX_WINDOWEDGE を足す (guest/delphiapp.golden)。
        // 最大化のボタン・大きさを変える枠を足したもの (guest/popsized.golden の maximizable・thick) も同じく WS_EX_WINDOWEDGE を
        // 足し、大きさを変える枠のあるものだけが WM_GETMINMAXINFO を受ける。
        // WS_VISIBLE は、題名の欄・システムメニュー・最小化のボタンのある大きさの無いポップアップだけを測った (Delphi の
        // TApplication、guest/createvis.golden: 作る列の後に ShowWindow(SW_SHOW) と同じ列を送る)。
        let visible = style & WS_VISIBLE != 0;
        let style = style & !WS_VISIBLE;
        let Some((ex_style, min_max)) = popup_frame(style) else { return Err(unsupported(API, User32Case::OtherThanHiddenPopup)) };
        let (origin, size) = popup_default([x, y, cx, cy]).ok_or(unsupported(API, User32Case::PopupDefaultPosition))?;
        if visible && !visible_popup_measured(style, size) {
            return Err(unsupported(API, User32Case::UnmeasuredVisiblePopup));
        }
        let rect = Rect { left: origin.0, top: origin.1, right: origin.0.saturating_add(size.0.cast_signed()), bottom: origin.1.saturating_add(size.1.cast_signed()) };
        return Ok(Placement { style: style | WS_CLIPSIBLINGS, ex_style, rect, overlapped, min_max, visible });
    };
    let rect = Rect { left, top, right: left.saturating_add(cx.cast_signed()), bottom: top.saturating_add(cy.cast_signed()) };
    Ok(Placement { style, ex_style, rect, overlapped, min_max: true, visible: false })
}

/// ポップアップの様式 `style` の拡張の様式と、WM_GETMINMAXINFO を送るか。
///
/// # 契約
/// - 拒む: WS_POPUP・WS_CLIPCHILDREN・WS_CLIPSIBLINGS の他が、枠の無いもの、題名の欄・システムメニュー・最小化のボタン、それに最大化のボタンか大きさを変える枠 (か両方) を足したもの以外 (Windows で測っていない) なら `None`
/// - 後: 枠の無いものは (0, 偽)。題名の欄のあるものは WS_EX_WINDOWEDGE と、大きさを変える枠があるときだけ真 (guest/popsized.golden の maximizable・captioned・thick・plain) @test(sake::guests popsized::the_default_host_matches_windows) @kani(user_popup_frame)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<(u32, bool)>)]
#[must_use]
pub const fn popup_frame(style: u32) -> Option<(u32, bool)> {
    let body = style & !(WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS);
    if body == 0 {
        return Some((0, false));
    }
    if body & !(WS_MAXIMIZEBOX | WS_THICKFRAME) == CAPTIONED_POPUP_BODY {
        return Some((WS_EX_WINDOWEDGE, body & WS_THICKFRAME != 0));
    }
    None
}

/// ポップアップの位置と大きさ `[x, y, cx, cy]` の、CW_USEDEFAULT を除いた左上と大きさ。
///
/// # 契約
/// - 拒む: CW_USEDEFAULT が四つの全てでも、どれでもないのでもなければ (Windows で測っていない) `None`
/// - 後: 四つとも CW_USEDEFAULT なら左上 (0, 0) と大きさ 0 (guest/popdefault.golden の window)。どれでもなければ渡した値 @test(sake::guests popdefault::the_default_host_matches_windows) @kani(user_popup_default_placement)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([u32; 4]) -> Option<((i32, i32), (u32, u32))>)]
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

/// 題名の欄・システムメニュー・最小化のボタンのあるポップアップ (実機で測った Delphi の TApplication の様式) か。
///
/// # 契約
/// - 後: WS_POPUP があり、WS_POPUP と WS_CLIPCHILDREN の他が `CAPTIONED_POPUP` なら真 @test(the_delphiapp_scenario_translated_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> bool)]
pub const fn is_captioned_popup(style: u32) -> bool {
    style & WS_POPUP != 0 && style & !(WS_POPUP | WS_CLIPCHILDREN) == CAPTIONED_POPUP
}

/// WM_GETMINMAXINFO の答え `info` (MINMAXINFO の 40 バイト) の追う大きさの範囲に収めた長方形 `rect`。
///
/// # 契約
/// - 拒む: 40 バイトでなければ `None`
/// - 後: 幅と高さを ptMaxTrackSize 以下、ptMinTrackSize 以上にした (左上は同じ) 長方形 @test(the_frame_scenario_translated_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(Rect, &[u8]) -> Option<Rect>)]
pub fn track(rect: Rect, info: &[u8]) -> Option<Rect> {
    let words: [u8; 40] = info.try_into().ok()?;
    let word = |at: usize| words.as_chunks::<4>().0.get(at).map(|bytes| i32::from_le_bytes(*bytes));
    let (min_x, min_y, max_x, max_y) = (word(6)?, word(7)?, word(8)?, word(9)?);
    let (width, height) = (rect.right.saturating_sub(rect.left), rect.bottom.saturating_sub(rect.top));
    let fit = |value: i32, min: i32, max: i32| value.min(max).max(min).max(0);
    Some(Rect { left: rect.left, top: rect.top, right: rect.left.saturating_add(fit(width, min_x, max_x)), bottom: rect.top.saturating_add(fit(height, min_y, max_y)) })
}

mod once;
mod styles;
pub use self::styles::{overlapped_style, visible_popup_measured};

//! 枠つきのウィンドウの大きさ: GetSystemMetrics・AdjustWindowRectEx・AdjustWindowRect・GetWindowRect・
//! GetClientRect・ClientToScreen・ScreenToClient・GetMenu と、枠の幅 ([`insets`])・WM_GETMINMAXINFO の初めの値 ([`min_max`])。
//!
//! 値は 96 DPI の Windows 実機 (guest/frame.golden) から。題名の欄か太い枠のあるウィンドウの枠は
//! 左右と下が 8 (SM_CXFRAME + SM_CXPADDEDBORDER)、上が 8 + 題名の欄の 23。

use super::api::{words, window_or_fail};
use super::input::SCREEN;
use super::{Rect, Window};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, access_violation};

/// 枠の大きさの関数。
pub static APIS: [Api; 8] = [
    api!("user32", "GetSystemMetrics", get_system_metrics, 1),
    api!("user32", "AdjustWindowRectEx", adjust_window_rect_ex, 4),
    api!("user32", "AdjustWindowRect", adjust_window_rect, 3),
    api!("user32", "GetWindowRect", get_window_rect, 2),
    api!("user32", "GetClientRect", get_client_rect, 2),
    api!("user32", "ClientToScreen", client_to_screen, 2),
    api!("user32", "ScreenToClient", screen_to_client, 2),
    api!("user32", "GetMenu", get_menu, 1),
];

/// WS_POPUP。
pub const WS_POPUP: u32 = 0x8000_0000;
/// WS_VISIBLE。
const WS_VISIBLE: u32 = 0x1000_0000;
/// WS_CLIPSIBLINGS。
pub const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
/// WS_CLIPCHILDREN。
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
/// WS_CAPTION (WS_BORDER | WS_DLGFRAME)。
pub const WS_CAPTION: u32 = 0x00C0_0000;
/// WS_SYSMENU。
pub const WS_SYSMENU: u32 = 0x0008_0000;
/// WS_THICKFRAME。
const WS_THICKFRAME: u32 = 0x0004_0000;
/// WS_MINIMIZEBOX。
pub const WS_MINIMIZEBOX: u32 = 0x0002_0000;
/// WS_MAXIMIZEBOX。
const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
/// 枠の幅を決める様式と、枠に関わらない様式 (これら以外の様式の枠は測っていない)。
const KNOWN_STYLES: u32 = WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
/// WS_EX_WINDOWEDGE。
pub const WS_EX_WINDOWEDGE: u32 = 0x0000_0100;
/// WS_EX_CLIENTEDGE。
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;

/// SM_CXFIXEDFRAME・SM_CYFIXEDFRAME。
const FIXED_FRAME: i32 = 3;
/// SM_CXFRAME・SM_CYFRAME (SM_CXPADDEDBORDER を足したものが、題名の欄か太い枠のある枠の幅)。
const FRAME: i32 = 4;
/// SM_CXPADDEDBORDER。
const PADDED_BORDER: i32 = 4;
/// SM_CYCAPTION。
const CAPTION: i32 = 23;
/// SM_CYMENU。
const MENU: i32 = 20;
/// SM_CXICON・SM_CYICON・SM_CXCURSOR・SM_CYCURSOR (96 DPI)。
const CURSOR: i32 = 32;
/// SM_CXEDGE・SM_CYEDGE。
const EDGE: i32 = 2;
/// SM_CXMINTRACK・SM_CYMINTRACK。
pub const MIN_TRACK: (i32, i32) = (136, 39);
/// SM_CXMAXTRACK・SM_CYMAXTRACK。
const MAX_TRACK: (i32, i32) = (SCREEN.x.saturating_add(20), SCREEN.y.saturating_add(20));

/// 測った GetSystemMetrics の値 (番号, 値)。
const METRICS: [(u32, i32); 26] = [
    (0, SCREEN.x),
    (1, SCREEN.y),
    (2, 17),
    (4, CAPTION),
    (5, 1),
    (6, 1),
    (7, FIXED_FRAME),
    (8, FIXED_FRAME),
    (11, CURSOR),
    (12, CURSOR),
    (13, CURSOR),
    (14, CURSOR),
    (15, MENU),
    (28, MIN_TRACK.0),
    (29, MIN_TRACK.1),
    (32, FRAME),
    (33, FRAME),
    (34, MIN_TRACK.0),
    (35, MIN_TRACK.1),
    (45, EDGE),
    (46, EDGE),
    (59, MAX_TRACK.0),
    (60, MAX_TRACK.1),
    (61, SCREEN.x.saturating_add(16)),
    (62, SCREEN.y.saturating_sub(32)),
    (92, PADDED_BORDER),
];
/// 番号の上限 (SM_REMOTECONTROL 0x2001 を含む範囲。これより大きいか負の番号は 0 と ERROR_INVALID_PARAMETER)。
const LAST_METRIC: u32 = 0x2003;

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
    /// - 前: なし
    /// - 後: 左・右・下を `border`、上を `top` だけ縮めた長方形 (飽和する) @test(the_frame_scenario_translated_matches_windows)
    #[must_use]
    pub fn client(self, rect: Rect) -> Rect {
        Rect {
            left: rect.left.saturating_add(self.border),
            top: rect.top.saturating_add(self.top),
            right: rect.right.saturating_sub(self.border),
            bottom: rect.bottom.saturating_sub(self.border),
        }
    }

    /// `rect` (クライアントの長方形) を囲むウィンドウの長方形。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: [`Insets::client`] の逆に広げた長方形 (飽和する) @test(the_frame_scenario_translated_matches_windows)
    #[must_use]
    pub fn window(self, rect: Rect) -> Rect {
        Rect {
            left: rect.left.saturating_sub(self.border),
            top: rect.top.saturating_sub(self.top),
            right: rect.right.saturating_add(self.border),
            bottom: rect.bottom.saturating_add(self.border),
        }
    }
}

/// 様式 `style`・拡張の様式 `ex_style`・メニューの有無 `menu` の枠の幅 (AdjustWindowRectEx と
/// WM_NCCALCSIZE の既定の処理が使う)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 測っていない様式 (WS_BORDER か WS_DLGFRAME の片方だけ、WS_CHILD、スクロールバー、WS_EX_WINDOWEDGE と WS_EX_CLIENTEDGE 以外の拡張の様式など) は `api` の `End`
/// - 後: 太い枠か題名の欄なら SM_CXFRAME + SM_CXPADDEDBORDER、他は 0 の枠。上には題名の欄なら SM_CYCAPTION、メニューなら SM_CYMENU を足し、WS_EX_CLIENTEDGE なら四辺に SM_CXEDGE を足す @test(the_frame_scenario_translated_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
pub fn insets(api: &'static str, style: u32, ex_style: u32, menu: bool) -> Result<Insets, End> {
    if style & !KNOWN_STYLES != 0 {
        return Err(unsupported(api, "測っていない様式の枠"));
    }
    if ex_style & !(WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE) != 0 {
        return Err(unsupported(api, "測っていない拡張の様式の枠"));
    }
    let caption = match style & WS_CAPTION {
        0 => false,
        WS_CAPTION => true,
        _ => return Err(unsupported(api, "WS_BORDER か WS_DLGFRAME の片方だけの枠")),
    };
    let mut border = if caption || style & WS_THICKFRAME != 0 { FRAME.saturating_add(PADDED_BORDER) } else { 0 };
    let mut top = border;
    if caption {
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
/// - 前: なし
/// - 拒む: [`insets`] の拒む様式は `api` の `End`
/// - 後: その様式の枠の幅 @test(the_frame_scenario_translated_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
pub fn window_insets(api: &'static str, window: &Window) -> Result<Insets, End> {
    insets(api, window.style, window.ex_style, false)
}

/// WM_GETMINMAXINFO に入れて渡す初めの値 (MINMAXINFO の 40 バイト)。
///
/// # 契約
/// - 前: なし
/// - 後: ptReserved は 0、ptMaxSize は画面を枠の幅だけ四方に広げた大きさ、ptMaxPosition は枠の幅の負、ptMinTrackSize・ptMaxTrackSize は SM_CXMINTRACK・SM_CXMAXTRACK の組 @test(the_frame_scenario_translated_matches_windows)
#[must_use]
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
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// # 契約
/// - 前: なし
/// - 拒む: 範囲の中の測っていない番号は `End`
/// - 後: 測った番号はその値。負か 0x2003 より大きい番号は 0 と ERROR_INVALID_PARAMETER。他の最後のエラーは、スレッドの最初の呼び出しなら 0、後は変えない
/// - 変える: env, win.user
/// - 失敗: 変えうる env, win.user — スレッドを覚えた後で最後のエラーを書く途中で止まる
fn get_system_metrics(win: &mut Windows, env: &mut Env<'_>, at: At, [index]: [u32; 1]) -> Result<Reply, End> {
    if index > LAST_METRIC {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    let value = METRICS.iter().find(|(known, _)| *known == index).map(|(_, value)| *value).ok_or(unsupported("GetSystemMetrics", "測っていない番号"))?;
    if win.user.metrics_threads.insert(at.thread) {
        return win.fail(env, at.thread, WinError::SUCCESS, value.cast_unsigned());
    }
    Ok(Reply::Return(value.cast_unsigned()))
}

/// `addr` の RECT を読み、`insets` の枠だけ広げて書き戻す。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 読み書きできれば広げた長方形を書いて TRUE。できなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn grow(win: &Windows, env: &mut Env<'_>, at: At, addr: u32, insets: Insets) -> Result<Reply, End> {
    let [left, top, right, bottom] = match words::<4>(win, env, addr)? {
        Ok(fields) => fields.map(u32::cast_signed),
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    write_rect(win, env, at, addr, insets.window(Rect { left, top, right, bottom }), TRUE)
}

/// `addr` へ長方形 `rect` を書き、`value` を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 書ければ `value`、書けなければ access violation @test(the_frame_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn write_rect(win: &Windows, env: &mut Env<'_>, at: At, addr: u32, rect: Rect, value: u32) -> Result<Reply, End> {
    match env.mem(win.process, |mem| mem.write(Va::new(addr), &rect.bytes()))? {
        Ok(()) => Ok(Reply::Return(value)),
        Err(fault) => Ok(Reply::Raise(access_violation(at.eip, fault))),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: [`insets`] の拒む様式なら `End`
/// - 後: 長方形をその様式の枠だけ広げて TRUE (最後のエラーは変えない)。読み書きできなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn adjust_window_rect_ex(win: &mut Windows, env: &mut Env<'_>, at: At, [rect, style, menu, ex_style]: [u32; 4]) -> Result<Reply, End> {
    let insets = insets("AdjustWindowRectEx", style, ex_style, menu != 0)?;
    grow(win, env, at, rect, insets)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`insets`] の拒む様式なら `End`
/// - 後: 拡張の様式を 0 にした AdjustWindowRectEx と同じ
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn adjust_window_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [rect, style, menu]: [u32; 3]) -> Result<Reply, End> {
    let insets = insets("AdjustWindowRect", style, 0, menu != 0)?;
    grow(win, env, at, rect, insets)
}

/// `hwnd` の長方形 (`pick` が選ぶ) を `rect` に書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。あれば選んだ長方形を書いて TRUE。書けなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーか長方形を書く途中で止まる
fn put_rect(win: &mut Windows, env: &mut Env<'_>, at: At, hwnd: u32, rect: u32, pick: fn(&Window) -> Rect) -> Result<Reply, End> {
    let window = match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let picked = pick(window);
    write_rect(win, env, at, rect, picked, TRUE)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 画面の座標のウィンドウの長方形を書いて TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_window_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, rect]: [u32; 2]) -> Result<Reply, End> {
    put_rect(win, env, at, hwnd, rect, |window| window.window)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 左上を 0,0 にしたクライアントの長方形を書いて TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_client_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, rect]: [u32; 2]) -> Result<Reply, End> {
    put_rect(win, env, at, hwnd, rect, |window| {
        let (width, height) = window.client.size();
        Rect { left: 0, top: 0, right: width.cast_signed(), bottom: height.cast_signed() }
    })
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 点にクライアントの左上の画面の座標を足して TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない)。読み書きできなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn client_to_screen(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, point]: [u32; 2]) -> Result<Reply, End> {
    move_point(win, env, at, hwnd, point, 1)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 点からクライアントの左上の画面の座標を引いて TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない)。読み書きできなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn screen_to_client(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, point]: [u32; 2]) -> Result<Reply, End> {
    move_point(win, env, at, hwnd, point, -1)
}

/// 点をクライアントの左上の画面の座標の `sign` 倍だけ動かす (ClientToScreen は 1、ScreenToClient は -1)。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 点を動かして TRUE (あふれは飽和)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない)。読み書きできなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn move_point(win: &mut Windows, env: &mut Env<'_>, at: At, hwnd: u32, point: u32, sign: i32) -> Result<Reply, End> {
    let origin = match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(window) => (window.client.left.saturating_mul(sign), window.client.top.saturating_mul(sign)),
        Err(reply) => return Ok(reply),
    };
    let [x, y] = match words::<2>(win, env, point)? {
        Ok(words) => words.map(u32::cast_signed),
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    write_point(win, env, at, point, [x.saturating_add(origin.0), y.saturating_add(origin.1)])
}

/// POINT を書いて TRUE。書けなければ access violation。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: `addr` へ x と y を書いて TRUE。書けなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn write_point(win: &Windows, env: &mut Env<'_>, at: At, addr: u32, point: [i32; 2]) -> Result<Reply, End> {
    let bytes: Vec<u8> = point.iter().flat_map(|value| value.to_le_bytes()).collect();
    match env.mem(win.process, |mem| mem.write(Va::new(addr), &bytes))? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(fault) => Ok(Reply::Raise(access_violation(at.eip, fault))),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: メニューを持つウィンドウは作れないので、あるウィンドウには 0 (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_menu(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(_) => Ok(Reply::Return(0)),
        Err(reply) => Ok(reply),
    }
}

/// CW_USEDEFAULT。
const CW_USEDEFAULT: u32 = 0x8000_0000;
/// CW_USEDEFAULT の重なるウィンドウの位置 (Windows 実機は重ねる位置を他のプロセスのウィンドウからも
/// 決めるので、ゲストは画面の中かだけを比べる)。
const DEFAULT_POSITION: (i32, i32) = (26, 26);
/// 重なるウィンドウの作れる様式 (題名の欄・システムメニュー・最小化のボタン・描画だけに効く様式)。
const OVERLAPPED_STYLES: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;

/// CreateWindowExA が決める様式と長方形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    /// ウィンドウの様式。
    pub style: u32,
    /// 拡張の様式。
    pub ex_style: u32,
    /// 画面の座標のウィンドウの長方形 (WM_GETMINMAXINFO の前)。
    pub rect: Rect,
    /// 重なるウィンドウか (WM_GETMINMAXINFO を送り、大きさを追う大きさの範囲に収める)。
    pub overlapped: bool,
}

/// CreateWindowExA の様式 `style`・`ex_style` と位置・大きさ `[x, y, cx, cy]` から決めるもの。
///
/// # 契約
/// - 前: なし
/// - 拒む: 隠れたポップアップと、題名の欄のある隠れた重なるウィンドウ以外の様式、拡張の様式、ポップアップの CW_USEDEFAULT、位置の片方だけか大きさの CW_USEDEFAULT は `End`
/// - 後: ポップアップは様式も長方形もそのまま。重なるウィンドウは WS_CLIPSIBLINGS と WS_EX_WINDOWEDGE を足し、CW_USEDEFAULT の位置を決まった位置にする @test(the_frame_scenario_translated_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
pub fn placement(style: u32, ex_style: u32, [x, y, cx, cy]: [u32; 4]) -> Result<Placement, End> {
    const API: &str = "CreateWindowExA";
    if ex_style != 0 {
        return Err(unsupported(API, "拡張の様式"));
    }
    if [cx, cy].contains(&CW_USEDEFAULT) {
        return Err(unsupported(API, "CW_USEDEFAULT の大きさ"));
    }
    let overlapped = style & WS_POPUP == 0;
    let (style, ex_style, (left, top)) = if overlapped {
        if style & !OVERLAPPED_STYLES != 0 || style & WS_CAPTION != WS_CAPTION {
            return Err(unsupported(API, "題名の欄・システムメニュー・最小化のボタン以外の様式の重なるウィンドウ"));
        }
        let origin = match (x == CW_USEDEFAULT, y == CW_USEDEFAULT) {
            (true, true) => DEFAULT_POSITION,
            (false, false) => (x.cast_signed(), y.cast_signed()),
            (true, false) | (false, true) => return Err(unsupported(API, "位置の片方だけの CW_USEDEFAULT")),
        };
        (style | WS_CLIPSIBLINGS, WS_EX_WINDOWEDGE, origin)
    } else {
        if style & !(WS_POPUP | WS_CLIPSIBLINGS | WS_CLIPCHILDREN) != 0 {
            return Err(unsupported(API, "隠れたポップアップ以外の様式"));
        }
        if [x, y].contains(&CW_USEDEFAULT) {
            return Err(unsupported(API, "ポップアップの CW_USEDEFAULT の位置"));
        }
        (style, 0, (x.cast_signed(), y.cast_signed()))
    };
    let rect = Rect { left, top, right: left.saturating_add(cx.cast_signed()), bottom: top.saturating_add(cy.cast_signed()) };
    Ok(Placement { style, ex_style, rect, overlapped })
}

/// WM_GETMINMAXINFO の答え `info` (MINMAXINFO の 40 バイト) の追う大きさの範囲に収めた長方形 `rect`。
///
/// # 契約
/// - 前: なし
/// - 拒む: 40 バイトでなければ `None`
/// - 後: 幅と高さを ptMaxTrackSize 以下、ptMinTrackSize 以上にした (左上は同じ) 長方形 @test(the_frame_scenario_translated_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
#[must_use]
pub fn track(rect: Rect, info: &[u8]) -> Option<Rect> {
    let words: [u8; 40] = info.try_into().ok()?;
    let word = |at: usize| words.as_chunks::<4>().0.get(at).map(|bytes| i32::from_le_bytes(*bytes));
    let (min_x, min_y, max_x, max_y) = (word(6)?, word(7)?, word(8)?, word(9)?);
    let (width, height) = (rect.right.saturating_sub(rect.left), rect.bottom.saturating_sub(rect.top));
    let fit = |value: i32, min: i32, max: i32| value.min(max).max(min).max(0);
    Some(Rect { left: rect.left, top: rect.top, right: rect.left.saturating_add(fit(width, min_x, max_x)), bottom: rect.top.saturating_add(fit(height, min_y, max_y)) })
}

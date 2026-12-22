//! 点の下のウィンドウ (user32 の `WindowFromPoint`)。Delphi の Forms はカーソルの下のコントロールをこれで探す (体験版 b502)。
//!
//! Windows 実機 (guest/formmove.golden。題名の欄がある大きさを変えられないウィンドウ) の決まり:
//! - 点の下の見えるウィンドウの手続きに WM_NCHITTEST (wParam 0、lParam は画面の点) を送り、HTTRANSPARENT でなければ (HTNOWHERE の他の
//!   知らない答えでも) そのウィンドウ。HTTRANSPARENT なら下のウィンドウ。最後のエラーは変えない。
//! - 題名の欄の内側 (左右と上から縁の幅より内) では手続きに尋ねずにそのウィンドウ。上の縁の残りは、アイコンとボタンと題名の
//!   並びで変わる ([`asks`])。
//! - 縁の幅と題名の欄までの高さは実行ファイルの求める Windows の版で変わる (版 6.0 からは 8 と 31、前は 3 と 26。guest/formedge.golden・
//!   formedge400.golden)。境の決まりは同じ。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::callback::{Arg, Then};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;

use super::frame::{FrameEra, Insets};
use super::hit::Hit;
use super::input::point_lparam;
use super::retrieve::WM_NCHITTEST;
use super::{Hwnd, Point, User, Window, frame};

/// 関数の表。
pub static APIS: [Api; 1] = [
    api!(User32, "WindowFromPoint", window_from_point),
];

/// HTCAPTION・HTBORDER。
const HTCAPTION: u32 = 2;
const HTBORDER: u32 = 18;

/// 測った枠の様式か: 題名の欄があり、大きさを変える枠の無い、ポップアップでも子でもないウィンドウ。
///
/// # 契約
/// - 後: 上の様式なら真 @kani(user_from_point_frame)
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32) -> bool)]
const fn measured_frame(style: u32) -> bool {
    frame::captioned(style) && style & (frame::WS_THICKFRAME | frame::WS_POPUP | super::family::WS_CHILD) == 0
}

/// 枠が `frame`、幅が `width` の測った枠のウィンドウの左上から (`x`, `y`) の点で、WindowFromPoint が手続きに尋ねるか。
///
/// # 契約
/// - 拒む: 上の縁の、一番上の行と題名の欄の内側の間 (アイコンとボタンと題名の並びで変わる) なら `None`
/// - 後: 題名の欄の内側では偽、一番上の行と題名の欄より下では真 @test(sake::guests formedge::the_default_host_matches_windows) @test(sake::guests formedge400::the_default_host_matches_windows) @kani(user_from_point_frame)
///
/// 篩型で絞らない: 点と幅はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Insets, i32, i32, i32) -> Option<bool>)]
const fn asks(frame: Insets, width: i32, x: i32, y: i32) -> Option<bool> {
    if y == 0 || y >= frame.top {
        return Some(true);
    }
    if y >= frame.border && x >= frame.border && x < width.saturating_sub(frame.border) {
        return Some(false);
    }
    None
}

/// 枠が `frame`、大きさが `size` の測った枠のウィンドウの左上から (`x`, `y`) の、クライアントの外の点の WM_NCHITTEST の既定の答え。
///
/// # 契約
/// - 拒む: 一番上の行と、題名の欄より下の外側から 2 画素の他は `None` (縁の内側の答えは一様でない)
/// - 後: 一番上の行は HTCAPTION、題名の欄より下の外側から 2 画素は HTBORDER @test(sake::guests formedge::the_default_host_matches_windows) @test(sake::guests formedge400::the_default_host_matches_windows) @kani(user_from_point_frame)
///
/// 篩型で絞らない: 点と大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(Insets, (i32, i32), i32, i32) -> Option<u32>)]
const fn frame_hit(frame: Insets, size: (i32, i32), x: i32, y: i32) -> Option<u32> {
    if y == 0 {
        return Some(HTCAPTION);
    }
    let outer = x < 2 || x >= size.0.saturating_sub(2) || y >= size.1.saturating_sub(2);
    if y >= frame.top && outer { Some(HTBORDER) } else { None }
}

/// ウィンドウの左上から見た点と、ウィンドウの大きさ。
///
/// # 契約
/// - 後: 左上からの x・y と、幅・高さ (回る) @test(sake::guests formmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: 点はどの値でも (引くだけ)
#[flux_rs::spec(fn(&Window, Point) -> ((i32, i32), i32, i32))]
const fn inside(window: &Window, pt: Point) -> ((i32, i32), i32, i32) {
    let rect = window.window;
    ((rect.right.wrapping_sub(rect.left), rect.bottom.wrapping_sub(rect.top)), pt.x.wrapping_sub(rect.left), pt.y.wrapping_sub(rect.top))
}

/// 枠 (クライアントの外) の点 `pt` の WM_NCHITTEST の既定の答え。
///
/// # 契約
/// - 拒む: [`measured_frame`] でないかメニューの行のあるウィンドウ、[`frame_hit`] の拒む点なら `None`
/// - 後: [`frame_hit`] @test(sake::guests formmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: 点はどの値でも (引くだけ)
#[flux_rs::spec(fn(&Window, FrameEra, Point) -> Option<u32>)]
pub(super) const fn default_hit(window: &Window, era: FrameEra, pt: Point) -> Option<u32> {
    if window.menu.is_some() || !measured_frame(window.style) {
        return None;
    }
    let (size, x, y) = inside(window, pt);
    frame_hit(frame::captioned_insets(era), size, x, y)
}

/// # 契約
/// - 拒む: 点の下が別のスレッドの、無効の、子のあるウィンドウか、手続きに尋ねるかを測っていない枠の点なら `End`
/// - 後: 点の下にこのプロセスの見えるウィンドウが無ければデスクトップ。題名の欄の内側ならそのウィンドウ。他は WM_NCHITTEST を送り、[`answered`] @test(sake::guests formmove::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn window_from_point(ctx: &mut Ctx<'_, '_, User>, (x, y): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "WindowFromPoint";
    let pt = Point { x: x.cast_signed(), y: y.cast_signed() };
    let Some(hwnd) = ctx.dll().window_at(pt) else { return Ok(Reply::Return(super::desktop::DESKTOP)) };
    let window = ctx.dll().window(hwnd.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if window.thread != ctx.at().thread {
        return Err(unsupported(API, User32Case::OtherThreadsWindow));
    }
    if super::family::enabled_answer(window.style) == 0 {
        return Err(unsupported(API, User32Case::DisabledOrMinimized));
    }
    if !window.children.is_empty() {
        return Err(unsupported(API, User32Case::FromPointWithChildren));
    }
    let asks = if window.client.contains(pt.x, pt.y) {
        true
    } else if window.menu.is_none() && measured_frame(window.style) {
        let ((width, _), x, y) = inside(window, pt);
        asks(frame::captioned_insets(frame::era(API, ctx.core())?), width, x, y).ok_or(unsupported(API, User32Case::NcHitTestOnFrame))?
    } else {
        return Err(unsupported(API, User32Case::NcHitTestOnFrame));
    };
    if !asks {
        return Ok(Reply::Return(hwnd.0));
    }
    super::api::send(ctx, hwnd, WM_NCHITTEST, Arg::Value(0), Arg::Value(point_lparam(pt)), Then::FromPoint { hwnd, pt })
}

/// WindowFromPoint の WM_NCHITTEST が `result` を答えた後。
///
/// # 契約
/// - 拒む: HTTRANSPARENT で、下にこのプロセスの別の見えるウィンドウがあれば `End`
/// - 後: HTTRANSPARENT ならデスクトップ、他は尋ねたウィンドウ @test(sake::guests formmove::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 答えはどの値でも (分けるだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd, Point, u32) -> Result<Reply, End>)]
pub(super) fn answered(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, pt: Point, result: u32) -> Result<Reply, End> {
    if Hit::of(result) != Hit::Transparent {
        return Ok(Reply::Return(hwnd.0));
    }
    let below = ctx.dll().windows.iter().any(|(other, window)| *other != hwnd && window.visible && super::family::listed(window.family) && window.window.contains(pt.x, pt.y));
    if below {
        return Err(unsupported("WindowFromPoint", User32Case::HitTransparent));
    }
    Ok(Reply::Return(super::desktop::DESKTOP))
}

//! 点の下のウィンドウ (user32 の `WindowFromPoint`)。Delphi の Forms はカーソルの下のコントロールをこれで探す (体験版 b502)。
//!
//! Windows 実機 (guest/formmove.golden。題名の欄がある大きさを変えられないウィンドウ。guest/formstay.golden。大きさを変えられ、
//! メニューと子のあるウィンドウ) の決まり:
//! - 点の下の見えるウィンドウの手続きに WM_NCHITTEST (wParam 0、lParam は画面の点) を送り、HTTRANSPARENT でなければ (HTNOWHERE の他の
//!   知らない答えでも) そのウィンドウ。HTTRANSPARENT なら下のウィンドウ (子なら親へ
//!   送り直す)。子の上なら、止めていない最も奥の子から始める。最後のエラーは変えない。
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

/// 測った枠の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Frame {
    /// 大きさを変えられない枠 (guest/formmove.golden)。
    Fixed,
    /// 大きさを変える枠 (guest/formstay.golden)。
    Sizing,
}

impl Frame {
    /// 枠の太さの決まり方 `era` での、この種類の枠 (題名の欄までで、メニューの行は含まない)。
    ///
    /// # 契約
    /// - 後: 縁は `Fixed` なら [`FrameEra::captioned`]、`Sizing` なら [`FrameEra::sizing`]。上はそれに題名の欄の高さを足したもの @test(sake::guests formedge400::the_default_host_matches_windows) @test(sake::guests formstay400::the_default_host_matches_windows) @kani(user_from_point_frame)
    ///
    /// 篩型で絞らない: 幅はどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(Frame, FrameEra) -> Insets)]
    const fn insets(self, era: FrameEra) -> Insets {
        frame::captioned_insets(match self {
            Self::Fixed => era.captioned(),
            Self::Sizing => FrameEra::sizing(),
        })
    }
}

/// 測った枠の様式か: 題名の欄がある、ポップアップでも子でもないウィンドウ。
///
/// # 契約
/// - 拒む: 上の様式でなければ `None`
/// - 後: WS_THICKFRAME があれば `Sizing`、無ければ `Fixed` @kani(user_from_point_frame)
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<Frame>)]
const fn measured_frame(style: u32) -> Option<Frame> {
    if !frame::captioned(style) || style & (frame::WS_POPUP | super::family::WS_CHILD) != 0 {
        return None;
    }
    Some(if style & frame::WS_THICKFRAME != 0 { Frame::Sizing } else { Frame::Fixed })
}

/// 種類が `kind`、枠が `frame`、幅が `width` の測った枠のウィンドウの左上から (`x`, `y`) の点で、WindowFromPoint が手続きに尋ねるか。
///
/// # 契約
/// - 拒む: 上の縁 (大きさを変えられない枠の一番上の行の他) と、大きさを変えられない枠の題名の欄の左右 (アイコンとボタンと題名の並びで変わる) なら `None`
/// - 後: 題名の欄の内側 (大きさを変える枠では右へ 1 画素広い) では偽、題名の欄より下と、大きさを変えられない枠の一番上の行と、大きさを変える枠の題名の欄の左右では真 @test(sake::guests formedge::the_default_host_matches_windows) @test(sake::guests formedge400::the_default_host_matches_windows) @test(sake::guests formstay::the_default_host_matches_windows) @test(sake::guests formstay400::the_default_host_matches_windows) @kani(user_from_point_frame)
///
/// 篩型で絞らない: 点と幅はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Frame, Insets, i32, i32, i32) -> Option<bool>)]
const fn asks(kind: Frame, frame: Insets, width: i32, x: i32, y: i32) -> Option<bool> {
    if y >= frame.top {
        return Some(true);
    }
    let inner = width.saturating_sub(frame.border);
    let right = match kind {
        Frame::Fixed => inner,
        Frame::Sizing => inner.saturating_add(1),
    };
    if y >= frame.border && x >= frame.border && x < right {
        return Some(false);
    }
    match kind {
        Frame::Fixed if y == 0 => Some(true),
        Frame::Sizing if y >= frame.border => Some(true),
        Frame::Fixed | Frame::Sizing => None,
    }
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
/// - 拒む: [`measured_frame`] の `Fixed` でないかメニューの行のあるウィンドウ、[`frame_hit`] の拒む点なら `None`
/// - 後: [`frame_hit`] @test(sake::guests formmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: 点はどの値でも (引くだけ)
#[flux_rs::spec(fn(&Window, FrameEra, Point) -> Option<u32>)]
pub(super) const fn default_hit(window: &Window, era: FrameEra, pt: Point) -> Option<u32> {
    if window.menu.is_some() || !matches!(measured_frame(window.style), Some(Frame::Fixed)) {
        return None;
    }
    let (size, x, y) = inside(window, pt);
    frame_hit(Frame::Fixed.insets(era), size, x, y)
}

/// # 契約
/// - 拒む: 点の下が別のスレッドか無効のウィンドウか、手続きに尋ねるかを測っていない枠の点なら `End`
/// - 後: 点の下にこのプロセスの見えるウィンドウが無ければデスクトップ。点の下は、止めていない見える子を内へ辿った先。題名の欄の内側ならそのウィンドウ。他は WM_NCHITTEST を送り、[`answered`] @test(sake::guests formmove::the_default_host_matches_windows)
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
    // 子の枠の点も手続きに尋ねる (Windows 実機 guest/formstay.golden の point.panel.edge)。
    let asks = if window.client.contains(pt.x, pt.y) || matches!(window.family, super::Family::Child { .. }) {
        true
    } else {
        let ((width, _), x, y) = inside(window, pt);
        let era = frame::era(API, ctx.core())?;
        measured_frame(window.style).and_then(|kind| asks(kind, kind.insets(era), width, x, y)).ok_or(unsupported(API, User32Case::NcHitTestOnFrame))?
    };
    if !asks {
        return Ok(Reply::Return(hwnd.0));
    }
    super::api::send(ctx, hwnd, WM_NCHITTEST, Arg::Value(0), Arg::Value(point_lparam(pt)), Then::FromPoint { hwnd, pt })
}

/// 子 `hwnd` の点 `pt` に、子の他の見える兄弟が重なるか。親の無いウィンドウなら、このプロセスの他の見えるウィンドウが重なるか。
///
/// # 契約
/// - 後: 上の答えと、子なら親 @test(sake::guests formstay::the_default_host_matches_windows) @test(sake::guests formmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルと点はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd, Point) -> (bool, Option<Hwnd>))]
fn beneath(user: &User, hwnd: Hwnd, pt: Point) -> (bool, Option<Hwnd>) {
    let shown = |other: Hwnd, window: &Window| other != hwnd && window.visible && window.window.contains(pt.x, pt.y);
    let Some(super::Family::Child { parent, .. }) = user.window(hwnd.0).map(|window| window.family) else {
        return (user.windows.iter().any(|(other, window)| shown(*other, window) && super::family::listed(window.family)), None);
    };
    let siblings = user.window(parent.0).map_or(&[][..], |above| &above.children);
    (siblings.iter().any(|child| user.window(child.0).is_some_and(|window| shown(*child, window))), Some(parent))
}

/// WindowFromPoint の WM_NCHITTEST が `result` を答えた後。
///
/// # 契約
/// - 拒む: HTTRANSPARENT で、下にこのプロセスの別の見えるウィンドウか、子なら別の見える兄弟があれば `End`
/// - 後: HTTRANSPARENT なら、子は親へ WM_NCHITTEST を送り直し、親の無いウィンドウはデスクトップ。他は尋ねたウィンドウ @test(sake::guests formmove::the_default_host_matches_windows) @test(sake::guests formstay::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 答えはどの値でも (分けるだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd, Point, u32) -> Result<Reply, End>)]
pub(super) fn answered(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, pt: Point, result: u32) -> Result<Reply, End> {
    if Hit::of(result) != Hit::Transparent {
        return Ok(Reply::Return(hwnd.0));
    }
    match beneath(ctx.dll(), hwnd, pt) {
        (true, _) => Err(unsupported("WindowFromPoint", User32Case::HitTransparent)),
        (false, None) => Ok(Reply::Return(super::desktop::DESKTOP)),
        (false, Some(parent)) => super::api::send(ctx, parent, WM_NCHITTEST, Arg::Value(0), Arg::Value(point_lparam(pt)), Then::FromPoint { hwnd: parent, pt }),
    }
}

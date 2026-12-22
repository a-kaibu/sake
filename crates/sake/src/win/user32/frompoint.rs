//! 画面の点のウィンドウ (user32 の `WindowFromPoint`)。
//!
//! Windows 実機 (808、guest/frompt.golden) で測った:
//! - 点の下の、見えて使えるウィンドウを前から、子を親より先に探す。隠れた子と使えない子は飛ばす。
//! - 見つけたウィンドウが呼んだスレッドのものなら、画面の点を lParam にした WM_NCHITTEST を送る。答えが HTTRANSPARENT なら次の
//!   ウィンドウへ移り、他の答え (HTNOWHERE・HTERROR も) ならそのウィンドウを返す。別のスレッドのウィンドウには何も送らずに返す。
//!   透かした子の次は、下に兄弟が無ければ親 (guest/formstay.golden、CI の Windows Server 2025)。
//! - 子の枠の点も手続きに尋ねる (guest/formstay.golden の point.panel.edge)。
//! - 題名の欄の内側 (左右と上から縁の幅より内) では手続きに尋ねずにそのウィンドウ。上の縁の残りは、アイコンとボタンと題名の
//!   並びで変わる ([`asks`]、guest/formmove.golden。題名の欄がある大きさを変えられないウィンドウ)。
//! - 縁の幅と題名の欄までの高さは実行ファイルの求める Windows の版で変わる (版 6.0 からは 8 と 31、前は 3 と 26。guest/formedge.golden・
//!   formedge400.golden)。境の決まりは同じ。
//! - 画面の外の点は NULL、画面の上でウィンドウの無い点はデスクトップ。最後のエラーは変えない。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::hit::Hit;
use crate::win::user32::input::point_lparam;
use crate::win::user32::retrieve::WM_NCHITTEST;
use crate::win::user32::frame::{FrameEra, Insets};
use crate::win::user32::{Family, Hwnd, Point, User, Window, desktop, family, frame};

/// 点のウィンドウの関数。
pub static APIS: [Api; 1] = [
    api!(User32, "WindowFromPoint", window_from_point),
];

/// 関数の名前 (扱わない使い方の報告に使う)。
const API: &str = "WindowFromPoint";

/// WS_DISABLED。
const WS_DISABLED: u32 = 0x0800_0000;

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
    if !frame::captioned(style) || style & (frame::WS_POPUP | family::WS_CHILD) != 0 {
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

/// 点 `pt` の下のウィンドウ `window` の手続きに WM_NCHITTEST を尋ねるか。
///
/// # 契約
/// - 拒む: クライアントの外で、子でも [`measured_frame`] の枠でもないウィンドウか、[`asks`] の拒む点は `NcHitTestOnFrame`。枠の太さの決まり方を測っていない版の実行ファイルなら `End`
/// - 後: クライアントと子なら真、枠なら [`asks`] @test(sake::guests formmove::the_default_host_matches_windows) @test(sake::guests formstay::the_default_host_matches_windows) @test(sake::guests formstay400::the_default_host_matches_windows) @test(sake::guests frompt::the_default_host_matches_windows)
///
/// 篩型で絞らない: 点はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Ctx<User>, &Window, Point) -> Result<bool, End>)]
fn window_asks(ctx: &Ctx<'_, '_, User>, window: &Window, pt: Point) -> Result<bool, End> {
    if window.client.contains(pt.x, pt.y) || matches!(window.family, Family::Child { .. }) {
        return Ok(true);
    }
    let ((width, _), x, y) = inside(window, pt);
    let era = frame::era(API, ctx.core())?;
    measured_frame(window.style).and_then(|kind| asks(kind, kind.insets(era), width, x, y)).ok_or(unsupported(API, User32Case::NcHitTestOnFrame))
}

/// 点 `pt` を含む `hwnd` とその子孫の、見えて使えるものを、当たりを確かめる順に `found` へ足す。
///
/// # 契約
/// - 拒む: 使えない最上位のウィンドウ (Windows で測っていない) は `DisabledTopLevelHit`
/// - 後: 子孫を親より先に、兄弟は前から足す。点を含まないか隠れたウィンドウと使えない子は、その子孫ごと足さない @test(sake::guests frompt::the_default_host_matches_windows)
/// - 変える: found
/// - 失敗: 変えうる found — 途中まで足して止まる
#[flux_rs::spec(fn(&User, Hwnd, Point, &mut Vec<Hwnd>) -> Result<(), User32Case>)]
fn gather(user: &User, hwnd: Hwnd, pt: Point, found: &mut Vec<Hwnd>) -> Result<(), User32Case> {
    let Some(window) = user.window(hwnd.0) else { return Ok(()) };
    if !window.visible || !window.window.contains(pt.x, pt.y) {
        return Ok(());
    }
    if window.style & WS_DISABLED != 0 {
        return if family::listed(window.family) { Err(User32Case::DisabledTopLevelHit) } else { Ok(()) };
    }
    for child in &window.children {
        gather(user, *child, pt, found)?;
    }
    found.push(hwnd);
    Ok(())
}

/// 点 `pt` を、`passed` (透かしたウィンドウ) の後から確かめる。
///
/// # 契約
/// - 拒む: [`gather`] と [`window_asks`] の拒むもの。透かしたのが、点の下に見える兄弟のある子か、手続きの中で壊されていれば (Windows で測っていない) `End`
/// - 後: 画面の外の点は NULL (guest/rawinput.golden の from.outside)。次のウィンドウが呼んだスレッドのものなら [`window_asks`] に従い WM_NCHITTEST を送る答えかそのハンドル、別のスレッドのものならそのハンドル、無ければデスクトップ @test(sake::guests frompt::the_default_host_matches_windows)
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&Ctx<User>, Point, Option<Hwnd>) -> Result<Reply, End>)]
fn ask(ctx: &Ctx<'_, '_, User>, pt: Point, passed: Option<Hwnd>) -> Result<Reply, End> {
    if !super::desktop::desktop_rect(ctx.dll().desktop.screen).contains(pt.x, pt.y) {
        return Ok(Reply::Return(0));
    }
    let user = ctx.dll();
    let mut found = Vec::new();
    for hwnd in user.desktop.stack.front_first().iter().filter(|hwnd| user.windows.get(hwnd).is_some_and(|window| window.visible)) {
        gather(user, *hwnd, pt, &mut found).map_err(|case| unsupported(API, case))?;
    }
    let mut rest = found.into_iter();
    let beside = |a: Hwnd, b: Hwnd| matches!((user.window(a.0).map(|window| window.family), user.window(b.0).map(|window| window.family)), (Some(Family::Child { parent, .. }), Some(Family::Child { parent: other, .. })) if parent == other);
    if let Some(passed) = passed
        && (!rest.any(|hwnd| hwnd == passed) || rest.clone().any(|hwnd| beside(passed, hwnd)))
    {
        return Err(unsupported(API, User32Case::HitTransparent));
    }
    let Some(hwnd) = rest.next() else { return Ok(Reply::Return(desktop::DESKTOP)) };
    let Some(window) = user.window(hwnd.0) else { return Ok(Reply::Return(desktop::DESKTOP)) };
    if window.thread != ctx.thread() {
        return Ok(Reply::Return(hwnd.0));
    }
    if !window_asks(ctx, window, pt)? {
        return Ok(Reply::Return(hwnd.0));
    }
    let args = [hwnd.0, WM_NCHITTEST, 0, point_lparam(pt)].map(Arg::Value).to_vec();
    Ok(Reply::Call(Callback { target: window.proc_addr, args, then: Then::FromPoint { hwnd, pt } }))
}

/// `WindowFromPoint(点)`。
///
/// # 契約
/// - 拒む: [`ask`] の拒むもの
/// - 後: [`ask`] の答え @test(sake::guests frompt::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn window_from_point(ctx: &mut Ctx<'_, '_, User>, (x, y): (u32, u32)) -> Result<Reply, End> {
    ask(ctx, Point { x: x.cast_signed(), y: y.cast_signed() }, None)
}

/// ウィンドウ `hwnd` の手続きが、点 `pt` の WM_NCHITTEST に `result` と答えた。
///
/// # 契約
/// - 拒む: [`ask`] の拒むもの
/// - 後: HTTRANSPARENT なら次のウィンドウを確かめる答え、他は `hwnd` @test(sake::guests frompt::the_default_host_matches_windows) @test(sake::guests formstay::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 答えはどの値でも (分けるだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd, Point, u32) -> Result<Reply, End>)]
pub(super) fn answered(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, pt: Point, result: u32) -> Result<Reply, End> {
    match Hit::of(result) {
        Hit::Transparent => ask(ctx, pt, Some(hwnd)),
        Hit::Client | Hit::Outside(_) => Ok(Reply::Return(hwnd.0)),
    }
}

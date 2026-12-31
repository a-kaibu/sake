//! 画面の点のウィンドウ (user32 の `WindowFromPoint`)。
//!
//! Windows 実機 (808、guest/frompt.golden) で測った:
//! - 点の下の、見えて使えるウィンドウを前から、子を親より先に探す。隠れた子と使えない子は飛ばす。
//! - 見つけたウィンドウが呼んだスレッドのものなら、画面の点を lParam にした WM_NCHITTEST を送る。答えが HTTRANSPARENT なら次の
//!   ウィンドウへ移り、他の答え (HTNOWHERE・HTERROR も) ならそのウィンドウを返す。別のスレッドのウィンドウには何も送らずに返す。
//!   透かした子の次は、点の下の次の兄弟 (guest/frompoint.golden)、無ければ親 (guest/formstay.golden、CI の Windows Server 2025)。
//! - 子の枠の点も手続きに尋ねる (guest/formstay.golden の point.panel.edge)。
//! - 題名の欄の内側 (左右と上から縁の幅より内) では手続きに尋ねずにそのウィンドウ。上の縁の残りは、アイコンとボタンと題名の
//!   並びで変わる ([`asks`]、guest/formmove.golden。題名の欄がある大きさを変えられないウィンドウ)。
//! - 縁の幅と題名の欄までの高さは実行ファイルの求める Windows の版で変わる (版 6.0 からは 8 と 31、前は 3 と 26。guest/formedge.golden・
//!   formedge400.golden)。境の決まりは同じ。
//! - 画面の外の点は NULL、画面の上でウィンドウの無い点はデスクトップ。最後のエラーは変えない。


use sake_user32_core::mapping::extent;
use crate::api::procedure_args;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, unsupported};
use sake::win::args::Coord;
use crate::then::UserThen;
use sake::win::callback::{Arg, Callback};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::hit::Hit;
use crate::input::point_lparam;
use crate::retrieve::WM_NCHITTEST;
use crate::frame::{FrameEra, Insets};
use crate::{Family, Hwnd, Point, User, Window, desktop, family, frame};
use sake_geom::Size;
use sake_user32_core::hit::{Bar, child_hit, Bounds, Frame, asks, frame_hit, measured_frame};

/// 点のウィンドウの関数。
pub static APIS: [Api; 1] = [
    row!(User32, "WindowFromPoint", window_from_point),
];

/// 関数の名前 (扱わない使い方の報告に使う)。
const API: &str = "WindowFromPoint";

/// WS_DISABLED。
const WS_DISABLED: u32 = 0x0800_0000;

/// 枠の太さの決まり方 `era` での、種類 `kind` の測った枠 (題名の欄までで、メニューの行は含まない)。
///
/// # 契約
/// - 後: 縁は `Fixed` なら [`FrameEra::captioned`]、`Sizing` なら [`FrameEra::sizing`]。上はそれに題名の欄の高さを足したもの @test(sake::guests formedge400::the_default_host_matches_windows) @test(sake::guests formstay400::the_default_host_matches_windows)
const fn insets(kind: Frame, era: FrameEra) -> Insets {
    frame::captioned_insets(match kind {
        Frame::Fixed => era.captioned(),
        Frame::Sizing => FrameEra::sizing(),
    })
}

/// `frame` の左右と下の縁と、上の縁。
///
/// # 契約
/// - 後: `frame` の border と top @test(sake::guests formedge::the_default_host_matches_windows)
const fn bounds(frame: Insets) -> Bounds {
    Bounds { border: frame.border, top: frame.top }
}

/// ウィンドウの左上から見た点と、ウィンドウの大きさ。
///
/// # 契約
/// - 後: 左上からの x・y と、幅・高さ (回る) @test(sake::guests formmove::the_default_host_matches_windows)
const fn inside(window: &Window, pt: Point) -> (Size<i32>, Point) {
    let rect = window.window;
    (extent(rect), rect.to_client(pt))
}

/// 枠 (クライアントの外) の点 `pt` の WM_NCHITTEST の既定の答え。
///
/// # 契約
/// - 拒む: [`measured_frame`] の `Fixed` でないかメニューの行のあるウィンドウ、[`frame_hit`] の拒む点なら `None`
/// - 後: [`frame_hit`]、題名の欄と大きさの枠のある子は [`child_hit`] @test(sake::guests childcaption::the_default_host_matches_windows) @test(sake::guests formmove::the_default_host_matches_windows)
pub(super) fn default_hit(window: &Window, menu: bool, era: FrameEra, pt: Point) -> Option<u32> {
    if matches!(window.family, Family::Child { .. }) && crate::child::nonclient::captioned_child(window.style, window.ex_style) {
        let (size, at) = inside(window, pt);
        let bar = if window.style & crate::frame::WS_VSCROLL != 0 { Bar::Vertical } else { Bar::None };
        return child_hit(bar, size, at);
    }
    if menu || !matches!(measured_frame(window.style), Some(Frame::Fixed)) {
        return None;
    }
    let (size, at) = inside(window, pt);
    frame_hit(bounds(insets(Frame::Fixed, era)), size, at)
}

/// 点 `pt` の下のウィンドウ `window` の手続きに WM_NCHITTEST を尋ねるか。
///
/// # 契約
/// - 拒む: クライアントの外で、子でも [`measured_frame`] の枠でもないウィンドウか、[`asks`] の拒む点は `NcHitTestOnFrame`。枠の太さの決まり方を測っていない版の実行ファイルなら `End`
/// - 後: クライアントと子なら真、枠なら [`asks`] @test(sake::guests formmove::the_default_host_matches_windows) @test(sake::guests formstay::the_default_host_matches_windows) @test(sake::guests formstay400::the_default_host_matches_windows) @test(sake::guests frompt::the_default_host_matches_windows)
fn window_asks(ctx: &Ctx<'_, '_, User>, window: &Window, pt: Point) -> Result<bool, End> {
    if window.client().contains(pt) || matches!(window.family, Family::Child { .. }) {
        return Ok(true);
    }
    let (size, at) = inside(window, pt);
    let era = frame::era(API, ctx.core())?;
    measured_frame(window.style).and_then(|kind| asks(kind, bounds(insets(kind, era)), size.width, at)).ok_or(unsupported(API, User32Case::NcHitTestOnFrame))
}

/// 点 `pt` を含む `hwnd` とその子孫の、見えて使えるものを、当たりを確かめる順に `found` へ足す。
///
/// # 契約
/// - 拒む: 使えない最上位のウィンドウ (Windows で測っていない) は `DisabledTopLevelHit`
/// - 後: 子孫を親より先に、兄弟は前から足す。点を含まないか隠れたウィンドウと使えない子は、その子孫ごと足さない @test(sake::guests frompt::the_default_host_matches_windows)
/// - 失敗: 変えうる found — 途中まで足して止まる
#[flux_rs::spec(fn(&User, Hwnd, Point, &mut Vec<Hwnd>) -> Result<(), User32Case>)]
fn gather(user: &User, hwnd: Hwnd, pt: Point, found: &mut Vec<Hwnd>) -> Result<(), User32Case> {
    let Some(window) = user.window(hwnd.0) else { return Ok(()) };
    if !window.visible() || !window.window.contains(pt) {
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
/// - 拒む: [`gather`] と [`window_asks`] の拒むもの。透かしたウィンドウが、手続きの中で点の下から無くなっていれば (Windows で測っていない) `End`
/// - 後: 画面の外の点は NULL (guest/rawinput.golden の from.outside)。次のウィンドウが呼んだスレッドのものなら [`window_asks`] に従い WM_NCHITTEST を送る答えかそのハンドル、別のスレッドのものならそのハンドル、無ければデスクトップ @test(sake::guests frompt::the_default_host_matches_windows) @test(sake::guests frompoint::the_default_host_matches_windows)
fn ask(ctx: &Ctx<'_, '_, User>, pt: Point, passed: Option<Hwnd>) -> Result<Reply, End> {
    if !super::desktop::desktop_rect(ctx.dll().desktop.screen()).contains(pt) {
        return Ok(Reply::Return(0));
    }
    let user = ctx.dll();
    let mut found = Vec::new();
    for hwnd in user.desktop.stack.front_first().iter().filter(|hwnd| user.windows.get(hwnd).is_some_and(super::Window::visible)) {
        gather(user, *hwnd, pt, &mut found).map_err(|case| unsupported(API, case))?;
    }
    let mut rest = found.into_iter();
    if let Some(passed) = passed
        && !rest.any(|hwnd| hwnd == passed)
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
    let args = procedure_args(hwnd, WM_NCHITTEST, Arg::Value(0), Arg::Value(point_lparam(pt)));
    Ok(Reply::Call(Callback { target: window.proc_addr, args, then: UserThen::FromPoint { hwnd, pt }.then() }))
}

/// `WindowFromPoint(点)`。
///
/// # 契約
/// - 拒む: [`ask`] の拒むもの
/// - 後: [`ask`] の答え @test(sake::guests frompt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Coord, Coord)) -> Result<Reply, End>)]
fn window_from_point(ctx: &mut Ctx<'_, '_, User>, (x, y): (Coord, Coord)) -> Result<Reply, End> {
    ask(ctx, Point { x: x.0, y: y.0 }, None)
}

/// ウィンドウ `hwnd` の手続きが、点 `pt` の WM_NCHITTEST に `result` と答えた。
///
/// # 契約
/// - 拒む: [`ask`] の拒むもの
/// - 後: HTTRANSPARENT なら次のウィンドウを確かめる答え、他は `hwnd` @test(sake::guests frompt::the_default_host_matches_windows) @test(sake::guests formstay::the_default_host_matches_windows)
pub(super) fn answered(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, pt: Point, result: u32) -> Result<Reply, End> {
    match Hit::of(result) {
        Hit::Transparent => ask(ctx, pt, Some(hwnd)),
        Hit::Client | Hit::Outside(_) => Ok(Reply::Return(hwnd.0)),
    }
}

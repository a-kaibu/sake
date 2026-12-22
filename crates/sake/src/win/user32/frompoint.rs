//! 画面の点のウィンドウ (user32 の `WindowFromPoint`)。
//!
//! Windows 実機 (808、guest/frompt.golden) で測った:
//! - 点の下の、見えて使えるウィンドウを前から、子を親より先に探す。隠れた子と使えない子は飛ばす。
//! - 見つけたウィンドウが呼んだスレッドのものなら、画面の点を lParam にした WM_NCHITTEST を送る。答えが HTTRANSPARENT なら次の
//!   ウィンドウへ移り、他の答え (HTNOWHERE・HTERROR も) ならそのウィンドウを返す。別のスレッドのウィンドウには何も送らずに返す。
//! - 画面の外の点は NULL、画面の上でウィンドウの無い点はデスクトップ。最後のエラーは変えない。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::hit::Hit;
use crate::win::user32::input::point_lparam;
use crate::win::user32::retrieve::WM_NCHITTEST;
use crate::win::user32::{Hwnd, Point, User, desktop, family};

/// 点のウィンドウの関数。
pub static APIS: [Api; 1] = [
    api!(User32, "WindowFromPoint", window_from_point),
];

/// 関数の名前 (扱わない使い方の報告に使う)。
const API: &str = "WindowFromPoint";

/// WS_DISABLED。
const WS_DISABLED: u32 = 0x0800_0000;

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
/// - 拒む: [`gather`] の拒むもの。透かしたのが子か、手続きの中で壊されていれば (Windows で測っていない) `End`
/// - 後: 画面の外の点は NULL (guest/rawinput.golden の from.outside)。次のウィンドウが呼んだスレッドのものなら WM_NCHITTEST を送る答え、別のスレッドのものならそのハンドル、無ければデスクトップ @test(sake::guests frompt::the_default_host_matches_windows)
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&Ctx<User>, Point, Option<Hwnd>) -> Result<Reply, End>)]
fn ask(ctx: &Ctx<'_, '_, User>, pt: Point, passed: Option<Hwnd>) -> Result<Reply, End> {
    if !super::desktop::desktop_rect(ctx.dll().desktop.screen).contains(pt.x, pt.y) {
        return Ok(Reply::Return(0));
    }
    let user = ctx.dll();
    let mut found = Vec::new();
    for hwnd in &user.desktop.zorder {
        gather(user, *hwnd, pt, &mut found).map_err(|case| unsupported(API, case))?;
    }
    let mut rest = found.into_iter();
    if let Some(passed) = passed
        && (!user.window(passed.0).is_some_and(|window| family::listed(window.family)) || !rest.any(|hwnd| hwnd == passed))
    {
        return Err(unsupported(API, User32Case::HitTransparent));
    }
    let Some(hwnd) = rest.next() else { return Ok(Reply::Return(desktop::DESKTOP)) };
    let Some(window) = user.window(hwnd.0) else { return Ok(Reply::Return(desktop::DESKTOP)) };
    if window.thread != ctx.thread() {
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
/// - 後: HTTRANSPARENT なら次のウィンドウを確かめる答え、他は `hwnd` @test(sake::guests frompt::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 答えはどの値でも (分けるだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd, Point, u32) -> Result<Reply, End>)]
pub(super) fn returned(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, pt: Point, result: u32) -> Result<Reply, End> {
    match Hit::of(result) {
        Hit::Transparent => ask(ctx, pt, Some(hwnd)),
        Hit::Client | Hit::Outside(_) => Ok(Reply::Return(hwnd.0)),
    }
}

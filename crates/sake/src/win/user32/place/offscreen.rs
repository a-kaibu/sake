//! 画面の外で準備してから見せるポップアップの SetWindowPos (BGI の体験版 47d8 の起動の順)。
//!
//! Windows 実機の順 (guest/bgiwin.golden。題名の欄がありメニューの無いポップアップ、プロセスのただ一つのウィンドウ):
//! - away: 隠れたウィンドウを SWP_NOSENDCHANGING・SWP_NOACTIVATE・SWP_NOREDRAW で画面の外へ置いて見せると、WM_WINDOWPOSCHANGED
//!   (既定の処理が WM_MOVE を送る) と、まだなら題名の欄のアイコンを尋ねる段だけを送る。活性にせず、描き直しも求めない。
//! - hide: 同じ旗で隠すと WM_WINDOWPOSCHANGED だけを送る。
//! - 様式に WS_VISIBLE を書き足す SetWindowLongA は、WM_STYLECHANGING と WM_STYLECHANGED だけで見えるようにする ([`revealable`])。
//! - size: 画面の外のまま SWP_NOMOVE・SWP_NOREDRAW・SWP_NOCOPYBITS で今と同じ大きさに置くと、WM_WINDOWPOSCHANGING の後で前面の
//!   活性のウィンドウになる。もう一度呼ぶと WM_WINDOWPOSCHANGING だけを送る (size2)。
//! - grow・shrink (guest/bgigrow.golden): 前面のまま同じ旗で違う大きさに置くと、左上を動かさずに WM_WINDOWPOSCHANGING・WM_NCCALCSIZE
//!   (wParam 1)・WM_WINDOWPOSCHANGED (既定の処理が WM_SIZE を送る) を送る。描き直しは求めず、WM_GETMINMAXINFO も送らない。
//! - frame: 前面のまま SWP_NOSIZE・SWP_NOZORDER・SWP_FRAMECHANGED で動かすと、WM_WINDOWPOSCHANGING・WM_NCCALCSIZE (wParam 1)・
//!   WM_NCPAINT・WM_ERASEBKGND・WM_WINDOWPOSCHANGED (既定の処理が WM_MOVE を送る) を送り、クライアントの全体が更新の領域に残る。
//!
//! どれも初めに最後のエラーを 0 にする。

use super::{HWND_NOTOPMOST, HWND_TOP, SWP_NOZORDER, WM_ERASEBKGND, WM_NCCALCSIZE, WM_NCPAINT, WS_CHILD};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::desktop::desktop_rect;
use crate::win::user32::input::api::OTHER_APP_WINDOW;
use crate::win::user32::input::{self, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use crate::win::user32::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::win::user32::{Hwnd, Rect, User, Window, frame, monitors};

/// away の旗 (SWP_NOSIZE | SWP_NOREDRAW | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOCOPYBITS | SWP_NOSENDCHANGING)。
const SHOW_AWAY: u32 = 0x0559;
/// away の WM_WINDOWPOSCHANGED の旗 (SWP_NOCLIENTSIZE などを足したもの)。
const SHOWN_AWAY: u32 = 0x1000_0D59;
/// hide の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOREDRAW | SWP_NOACTIVATE | SWP_HIDEWINDOW | SWP_NOCOPYBITS | SWP_NOSENDCHANGING)。
const HIDE_AWAY: u32 = 0x059B;
/// hide の WM_WINDOWPOSCHANGED の旗 (SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE を足したもの)。
const HIDDEN_AWAY: u32 = HIDE_AWAY | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;
/// size の旗 (SWP_NOMOVE | SWP_NOREDRAW | SWP_NOCOPYBITS)。
const FRONT: u32 = 0x010A;
/// 大きさを変える size の WM_NCCALCSIZE の WINDOWPOS の旗。
const RESIZE_CALC: u32 = FRONT | SWP_NOZORDER | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;
/// 大きさを変える size の WM_WINDOWPOSCHANGED の旗。
const RESIZED: u32 = FRONT | seq::SWP_NOCLIENTMOVE;
/// frame の旗 (SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED)。
const SETTLE: u32 = 0x0025;
/// frame の WM_NCCALCSIZE の WINDOWPOS の旗。
const SETTLE_CALC: u32 = SETTLE | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;
/// frame の WM_WINDOWPOSCHANGED の旗 (SWP_NOZORDER は他のプロセスのウィンドウとの Z 順で実行ごとに変わるので測っていない。渡した値のまま)。
const SETTLED: u32 = SETTLE | seq::SWP_NOCLIENTSIZE;

/// SetWindowPos の後ろの窓と旗の、この順で測った形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Shape {
    /// away: 画面の外へ置いて見せる。
    ShowAway,
    /// hide: 隠す。
    HideAway,
    /// size: 画面の外のまま前面の活性のウィンドウにする。
    Front,
    /// frame: 前面のまま動かして枠を計り直す。
    Settle,
}

/// 後ろの窓 `after` と旗 `flags` が、この順で測った形か。
///
/// # 契約
/// - 拒む: 測った四つの組の他は `None` (SetWindowPos の他の形の扱いに回る)
/// - 後: 測った組ならその形 @kani(user_offscreen_shape) @test(sake::guests bgiwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<Shape>)]
pub(in crate::win::user32) const fn shape(after: u32, flags: u32) -> Option<Shape> {
    match (after, flags) {
        (HWND_NOTOPMOST, SHOW_AWAY) => Some(Shape::ShowAway),
        (HWND_NOTOPMOST, HIDE_AWAY) => Some(Shape::HideAway),
        (HWND_NOTOPMOST, FRONT) => Some(Shape::Front),
        (HWND_TOP, SETTLE) => Some(Shape::Settle),
        _ => None,
    }
}

/// 呼んだ時の活性。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Activity {
    /// 活性のウィンドウが無く、他のアプリが前面。
    Nobody,
    /// このウィンドウが前面で活性。
    Foreground,
    /// 他 (別のウィンドウが活性、前面でない活性、ホストのウィンドウがフォーカスを失った)。
    Other,
}

/// 渡した大きさと今の大きさの関係。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Sizing {
    /// 今と同じ (大きさを変えない形も)。
    Same,
    /// 違う大きさで、枠を除いたクライアントが空でない。
    Resized,
    /// 違う大きさで、枠を除くとクライアントが残らない。
    Emptied,
}

/// 今の大きさ `now`、今のクライアントの大きさ `client` のウィンドウを大きさ `wanted` にするのがどれか。
///
/// # 契約
/// - 後: `wanted` が `now` と同じなら `Same`、幅も高さも枠 (`now` と `client` の差) より大きければ `Resized`、他は `Emptied` @kani(user_offscreen_sizing) @test(sake::guests bgigrow::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn((u32, u32), (u32, u32), (i32, i32)) -> Sizing)]
pub(in crate::win::user32) const fn sizing(now: (u32, u32), client: (u32, u32), wanted: (i32, i32)) -> Sizing {
    let (frame_width, frame_height) = (now.0.saturating_sub(client.0), now.1.saturating_sub(client.1));
    if wanted.0 >= 0 && wanted.1 >= 0 && wanted.0.cast_unsigned() == now.0 && wanted.1.cast_unsigned() == now.1 {
        Sizing::Same
    } else if wanted.0 > 0 && wanted.1 > 0 && wanted.0.cast_unsigned() > frame_width && wanted.1.cast_unsigned() > frame_height {
        Sizing::Resized
    } else {
        Sizing::Emptied
    }
}

/// 呼んだ時のウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) struct Stage {
    /// 題名の欄がありメニューの無いポップアップで、クライアントの大きさが 0 でない。
    pub popup: bool,
    /// 見える。
    pub visible: bool,
    /// 動かす前 (away だけは動かした後) の長方形が画面と重ならない。
    pub away: bool,
    /// 渡した大きさと今の大きさ。
    pub sizing: Sizing,
    /// 活性。
    pub activity: Activity,
}

/// 形 `shape` を、その時のウィンドウ `stage` で測ったか。
///
/// # 契約
/// - 拒む: 題名の欄がありメニューの無い大きさのあるポップアップでなければ `OffscreenOtherWindow`、画面と重なる、前面でないかクライアントが残らないのに大きさを変える、見えるかと活性が測った組でなければ `OffscreenOtherStage` @kani(user_offscreen_stage)
/// - 後: 測った組なら `Ok(())` @kani(user_offscreen_stage)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(Shape, Stage) -> Result<(), User32Case>)]
pub(in crate::win::user32) const fn measured(shape: Shape, stage: Stage) -> Result<(), User32Case> {
    if !stage.popup {
        return Err(User32Case::OffscreenOtherWindow);
    }
    let known = matches!(
        (shape, stage.visible, stage.activity, stage.sizing),
        (Shape::ShowAway, false, Activity::Nobody, Sizing::Same)
            | (Shape::HideAway | Shape::Front, true, Activity::Nobody, Sizing::Same)
            | (Shape::Front, true, Activity::Foreground, Sizing::Same | Sizing::Resized)
            | (Shape::Settle, true, Activity::Foreground, Sizing::Same)
    );
    if known && stage.away { Ok(()) } else { Err(User32Case::OffscreenOtherStage) }
}

/// `window` が題名の欄がありメニューの無い、クライアントの大きさが 0 でないポップアップか。
///
/// # 契約
/// - 後: 上の答え @test(sake::guests bgiwin::the_default_host_matches_windows)
fn is_sized_popup(window: &Window) -> bool {
    let (width, height) = window.client.size();
    window.style & frame::WS_CAPTION == frame::WS_CAPTION
        && window.style & (frame::WS_POPUP | WS_CHILD) == frame::WS_POPUP
        && window.menu.is_none()
        && width != 0
        && height != 0
}

/// 様式を `kept` に書き換えるのが、この順で測った、画面の外の隠れたポップアップに WS_VISIBLE だけを足す形か (Windows 実機
/// guest/bgiwin.golden の style)。
///
/// # 契約
/// - 後: 題名の欄のアイコンをもう尋ねた隠れた [`is_sized_popup`] が画面 `screen` と重ならず、`kept` が今の様式に WS_VISIBLE だけを足したものなら真 @test(sake::guests bgiwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(Rect, &Window, u32) -> bool)]
pub(super) fn revealable(screen: Rect, window: &Window, kept: u32) -> bool {
    !window.visible && window.caption_icons_asked && is_sized_popup(window) && !monitors::on_screen(screen, window.window) && kept == window.style | crate::win::user32::api::WS_VISIBLE
}

/// SetWindowPos の形 `shape` の列を始める (`rect` は渡した左、上、幅、高さ)。
///
/// # 契約
/// - 拒む: [`measured`] の拒むウィンドウなら `End`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 先頭の説明の順の列を始めて TRUE @test(sake::guests bgiwin::the_default_host_matches_windows) @test(sake::guests bgigrow::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 長方形か移す先を覚えた後で列を始める途中で止まる
/// - 順序: 長方形か移す先を覚えてから列を始める
///
/// 篩型で絞らない: 番地や長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Shape, [i32; 4]) -> Result<Reply, End>)]
pub(super) fn place(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, shape: Shape, rect: [i32; 4]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let at = ctx.at();
    let activation = &ctx.dll().desktop.activation;
    let activity = match (activation.focused(), activation.active(), activation.behind()) {
        (true, None, _) => Activity::Nobody,
        (true, Some(active), false) if active == handle => Activity::Foreground,
        _ => Activity::Other,
    };
    let window = ctx.dll().window(handle.0).ok_or(crate::win::state("置くウィンドウが無い"))?;
    let asked = window.caption_icons_asked;
    let now = window.window;
    let [left, top, cx, cy] = rect;
    let (dx, dy) = (left.wrapping_sub(now.left), top.wrapping_sub(now.top));
    let target = shifted(now, dx, dy);
    let stage = Stage {
        popup: is_sized_popup(window),
        visible: window.visible,
        away: !monitors::on_screen(desktop_rect(ctx.dll().desktop.screen), if shape == Shape::ShowAway { target } else { now }),
        sizing: if shape == Shape::Front { sizing(now.size(), window.client.size(), (cx, cy)) } else { Sizing::Same },
        activity,
    };
    measured(shape, stage).map_err(|case| unsupported(API, case))?;
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let changed = |after, flags| send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after, flags }, Check::Nothing);
    let changing = |after, rect, flags| send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after, rect, flags }), Check::Nothing);
    let mut steps = vec![Step::Succeed];
    match shape {
        Shape::ShowAway => {
            if let Some(window) = ctx.dll_mut().windows.get_mut(&handle) {
                window.window = target;
                window.client = shifted(window.client, dx, dy);
            }
            steps.extend([Step::Effect(Effect::Reveal(handle)), changed(OTHER_APP_WINDOW, SHOWN_AWAY)]);
            if !asked {
                steps.extend(crate::win::user32::caption::ask_icons(ctx.dll_mut(), handle));
            }
        }
        Shape::HideAway => steps.extend([Step::Effect(Effect::Hide(handle)), changed(OTHER_APP_WINDOW, HIDDEN_AWAY)]),
        Shape::Front => {
            steps.push(changing(OTHER_APP_WINDOW, rect, FRONT));
            if activity == Activity::Nobody {
                steps.extend([
                    changing(OTHER_APP_WINDOW, [0; 4], input::SWP_ZORDER),
                    Step::Effect(Effect::Activate(handle)),
                    send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(input::OTHER_APP_THREAD), Check::Nothing),
                    send(WM_NCACTIVATE, Param::Value(1), Param::Value(0), Check::Nothing),
                    send(WM_ACTIVATE, Param::Value(1), Param::Value(0), Check::Nothing),
                    Step::FocusIfNone(handle),
                ]);
            }
            if stage.sizing == Sizing::Resized {
                ctx.dll_mut().placing.insert(handle, Rect { right: now.left.wrapping_add(cx), bottom: now.top.wrapping_add(cy), ..now });
                steps.extend([
                    send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: OTHER_APP_WINDOW, flags: RESIZE_CALC }, Check::CalcSize(handle)),
                    changed(OTHER_APP_WINDOW, RESIZED),
                ]);
            }
        }
        Shape::Settle => {
            ctx.dll_mut().placing.insert(handle, target);
            steps.extend([
                changing(HWND_TOP, rect, SETTLE),
                send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: HWND_TOP, flags: SETTLE_CALC }, Check::CalcSize(handle)),
                Step::Effect(Effect::Invalidate(handle)),
                send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
                send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
                changed(HWND_TOP, SETTLED),
            ]);
        }
    }
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

/// 長方形を (dx, dy) だけずらす (座標は 32 ビットで回る)。
///
/// # 契約
/// - 後: 左右に dx、上下に dy を足した長方形。大きさは変わらない @kani(user_offscreen_shift)
///
/// 篩型で絞らない: 座標はどの値でも (回る足し算だけ)
#[flux_rs::spec(fn(Rect, i32, i32) -> Rect)]
pub(in crate::win::user32) const fn shifted(rect: Rect, dx: i32, dy: i32) -> Rect {
    Rect { left: rect.left.wrapping_add(dx), top: rect.top.wrapping_add(dy), right: rect.right.wrapping_add(dx), bottom: rect.bottom.wrapping_add(dy) }
}

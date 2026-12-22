//! 押しボタンとチェックボックスのメッセージ: 印・押した形・フォーカスと、WM_COMMAND の知らせ。
//!
//! Windows 実機 (guest/ctlpaint.golden) の順:
//! - BM_SETCHECK は印が変わるときだけその場で描き直す。答えは 0。
//! - WM_LBUTTONDOWN は、フォーカスが無ければ移し、マウスを捕まえて押した形で描き直す。WM_LBUTTONUP は押した形をやめて描き直し、
//!   自動のチェックボックスなら印を替えて描き直し、親へ WM_COMMAND (番号、自分) を送る。BM_CLICK はその二つを続けて行う。
//! - 捕まえている間に中を動くポインタの WM_MOUSEMOVE は、押した形のまま描き直す (guest/dxmenu.golden)。
//! - フォーカスを失うボタンは、その場の描き直しの他に、更新の領域に入る (親へ WM_PAINT が後で届く)。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::{Reply, state};
use super::super::family::{self, Family};
use super::super::seq::{self, Done, Effect, Send, Step, WM_KILLFOCUS, WM_SETFOCUS};
use super::super::{Hwnd, Role};
use super::super::accel::WM_COMMAND;
use super::super::input::{WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE};
use super::{BS_DEFPUSHBUTTON, Control, Kind};
use super::paint;

/// BM_GETCHECK。
pub(super) const BM_GETCHECK: u32 = 0x00F0;
/// BM_SETCHECK。
pub(super) const BM_SETCHECK: u32 = 0x00F1;
/// BM_GETSTATE。
pub(super) const BM_GETSTATE: u32 = 0x00F2;
/// BM_CLICK。
pub(super) const BM_CLICK: u32 = 0x00F5;
/// WM_CAPTURECHANGED。
pub(super) const WM_CAPTURECHANGED: u32 = 0x0215;
/// BST_CHECKED。
const BST_CHECKED: u32 = 1;
/// ボタンの処理の名前 (止めたときの文)。
const API: &str = "ControlProc";

/// 押しボタン `hwnd` を既定にするか、既定をやめる (様式の BS_DEFPUSHBUTTON も。壊れていれば何もしない)。
///
/// # 契約
/// - 拒む: 押しボタンでなければ内部の不変条件の違反
/// - 後: 既定の印と様式の BS_DEFPUSHBUTTON が `default` @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
pub(in crate::win::user32) fn set_default(user: &mut User, hwnd: Hwnd, default: bool) -> Result<(), End> {
    let Some(window) = user.window(hwnd.0) else {
        return Ok(());
    };
    let Role::Control(Control { kind: Kind::PushButton { .. }, .. }) = &window.role else {
        return Err(state("既定にする押しボタンが無い"));
    };
    let style = window.style & !BS_DEFPUSHBUTTON | if default { BS_DEFPUSHBUTTON } else { 0 };
    if let Some(window) = user.windows.get_mut(&hwnd) {
        window.style = style;
    }
    if let Some(Control { kind: Kind::PushButton { default: slot }, .. }) = user.control_mut(hwnd) {
        *slot = default;
    }
    Ok(())
}

/// ボタンの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// 印があるか (押しボタンは `None`)。
    pub checked: Option<bool>,
    /// 押されて見えるか。
    pub pressed: bool,
    /// フォーカスがあるか。
    pub focused: bool,
}

impl Shown {
    /// BM_GETSTATE の答え (BST_CHECKED・BST_PUSHED・BST_FOCUS と、マウスで押している間の、記録の無い 0x60)。
    ///
    /// # 契約
    /// - 後: 印は 1、押された見かけは 0x64、フォーカスは 8 の和 @test(sake::guests dxmenu::the_default_host_matches_windows) @kani(user_button_state_bits)
    ///
    /// 篩型で絞らない: 定数の和 (証明 user_button_state_bits が範囲を確かめる)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn bits(self) -> u32 {
        let checked = if matches!(self.checked, Some(true)) { 1 } else { 0 };
        let pressed = if self.pressed { 0x64 } else { 0 };
        let focused = if self.focused { 8 } else { 0 };
        checked | pressed | focused
    }
}

/// マウスの引数 `lparam` の点が、大きさ (`width`, `height`) のクライアントの中か。
///
/// # 契約
/// - 後: 符号つき 16 ビットの x と y が共に 0 以上で大きさより小さければ真 @kani(user_button_point)
///
/// 篩型で絞らない: 引数はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, (u32, u32)) -> bool)]
pub(super) fn point_inside(lparam: u32, (width, height): (u32, u32)) -> bool {
    let [x0, x1, y0, y1] = lparam.to_le_bytes();
    let (x, y) = (u16::from_le_bytes([x0, x1]), u16::from_le_bytes([y0, y1]));
    x < 0x8000 && y < 0x8000 && u32::from(x) < width && u32::from(y) < height
}

/// 押す段: フォーカスを移し、捕まえ、押した形で描く。
///
/// # 契約
/// - 後: フォーカスが無ければ移す段、捕まえる段、押した形にする段、描き直す段 @test(sake::guests ctlpaint::the_default_host_matches_windows)
fn press_steps(hwnd: Hwnd) -> Vec<Step> {
    vec![Step::Focus(hwnd), Step::Effect(Effect::Capture(hwnd)), Step::Effect(Effect::Press { hwnd, pressed: true }), Step::Repaint(hwnd)]
}

/// ボタンの中で放す段: 捕まえと押した形をやめ、自動のチェックボックスは印を替え、親へ知らせる。
///
/// # 契約
/// - 拒む: 親の無いボタンなら内部の不変条件の違反
/// - 後: 放して描く段、自動のチェックボックスなら印を替えて描く段、WM_COMMAND の段 @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn release_steps(user: &User, hwnd: Hwnd, kind: &Kind) -> Result<Vec<Step>, End> {
    let Some(Family::Child { parent, id }) = user.window(hwnd.0).map(|window| window.family) else {
        return Err(state("親の無いボタン"));
    };
    let mut steps = vec![Step::Effect(Effect::Press { hwnd, pressed: false }), Step::Repaint(hwnd)];
    if matches!(kind, Kind::CheckBox { automatic: true, .. }) {
        steps.push(Step::Effect(Effect::Toggle(hwnd)));
        steps.push(Step::Repaint(hwnd));
    }
    steps.push(Step::Effect(Effect::Release(hwnd)));
    steps.push(Step::Send(Send::values(parent, WM_COMMAND, id & 0xFFFF, hwnd.0)));
    Ok(steps)
}

/// ボタン `hwnd` のメッセージ。
///
/// # 契約
/// - 拒む: BST_CHECKED より大きい BM_SETCHECK、見えないか使えないボタンか他のウィンドウが捕まえている間のマウスのメッセージと BM_CLICK、押したまま外へ出たポインタなら `End`。ボタンでなければ内部の不変条件の違反
/// - 後: モジュールの説明の順の列。BM_GETCHECK は印、BM_GETSTATE は [`Shown::bits`] @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始めた後で描く途中で止まる
///
/// 篩型で絞らない: メッセージの番号と引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, (wparam, lparam): (u32, u32)) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let user = ctx.dll();
    let (window, control) = paint::control(user, hwnd)?;
    let (kind, pressed) = (control.kind.clone(), control.pressed);
    let checked = match kind {
        Kind::CheckBox { checked, .. } => Some(checked),
        Kind::TextStatic | Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::GroupBox | Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::Progress { .. } | Kind::RichEdit { .. } => None,
    };
    let steps = match message {
        BM_GETCHECK => return Ok(Reply::Return(u32::from(checked == Some(true)))),
        BM_GETSTATE => {
            let focused = user.queues.get(&window.thread).is_some_and(|queue| queue.focus.hwnd() == Some(hwnd));
            return Ok(Reply::Return(Shown { checked, pressed, focused }.bits()));
        }
        BM_SETCHECK => {
            if wparam > BST_CHECKED {
                return Err(unsupported(API, User32Case::IndeterminateCheck));
            }
            match checked {
                Some(old) if old != (wparam == BST_CHECKED) => vec![Step::Effect(Effect::Toggle(hwnd)), Step::Repaint(hwnd)],
                Some(_) | None => return Ok(Reply::Return(0)),
            }
        }
        WM_SETFOCUS => vec![Step::Repaint(hwnd)],
        WM_KILLFOCUS => {
            let mut steps = vec![Step::Repaint(hwnd)];
            if family::shown(user, hwnd) {
                steps.push(Step::Effect(Effect::Invalidate(hwnd)));
            }
            steps
        }
        _ => {
            if !family::shown(user, hwnd) {
                return Err(unsupported(API, User32Case::HiddenButtonClick));
            }
            let captured = user.desktop.capture;
            match message {
                WM_LBUTTONDOWN | BM_CLICK if window.style & family::WS_DISABLED != 0 || captured.is_some_and(|other| other != hwnd) => {
                    return Err(unsupported(API, User32Case::DisabledButtonPress));
                }
                WM_LBUTTONDOWN => press_steps(hwnd),
                BM_CLICK => {
                    let mut steps = press_steps(hwnd);
                    steps.extend(release_steps(user, hwnd, &kind)?);
                    steps
                }
                WM_LBUTTONUP | WM_MOUSEMOVE if !pressed => return Ok(Reply::Return(0)),
                WM_LBUTTONUP | WM_MOUSEMOVE if !point_inside(lparam, window.client.size()) => return Err(unsupported(API, User32Case::ButtonDragOutside)),
                WM_LBUTTONUP => release_steps(user, hwnd, &kind)?,
                WM_MOUSEMOVE => vec![Step::Repaint(hwnd)],
                _ => return Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
            }
        }
    };
    seq::run(ctx, thread, steps, Done::Value(0))
}

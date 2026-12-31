//! 押しボタンとチェックボックスのメッセージ: 印・押した形・フォーカスと、WM_COMMAND の知らせ。
//!
//! Windows 実機 (guest/ctlpaint.golden・guest/ctlinput.golden・guest/dlgspy.golden) の順:
//! - BM_SETCHECK は印が変わるときだけその場で描き直す。答えは 0。
//! - WM_LBUTTONDOWN・WM_LBUTTONDBLCLK とスペースの WM_KEYDOWN は、フォーカスが無ければ移し、マウスを捕まえて、自分へ BM_SETSTATE を
//!   送る。BM_SETSTATE は形を覚えてその場で描き直す (押しボタンは、形が変わったなら終わりに最後のエラーを 0 にする)。
//! - WM_LBUTTONUP とスペースの WM_KEYUP は捕まえを終える。押した形なら BM_SETSTATE (0) を、自動のチェックボックスならさらに BM_SETCHECK
//!   (逆の印) を自分へ送り、捕まえをやめて WM_CAPTURECHANGED を受け、親へ WM_COMMAND (番号、自分) を送る。点がボタンの外でも、押した
//!   形のままなら同じ。BM_CLICK は WM_LBUTTONDOWN と WM_LBUTTONUP を続けて自分へ送る。
//! - 左のボタンで捕まえている間の WM_MOUSEMOVE は、点が中かを BM_SETSTATE で自分へ送る。
//! - フォーカスを失うボタンは、その場の描き直しの他に、更新の領域に入る (消去は求めない)。BM_SETSTYLE は様式を替え、lParam が 0 で
//!   なければ消去と共に描き直しを求める (次の WM_PAINT が WM_ERASEBKGND を自分へ送る)。

use sake_user32_core::control::calc::{Bit, low_word};
use crate::seq::Words;
use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::{Reply, state};
use super::super::family::{self, Family};
use super::super::seq::{self, Done, Effect, Hold, Send, Step, WM_KILLFOCUS, WM_SETFOCUS};
use super::super::accel::WM_COMMAND;
use super::super::input::{WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE};
use super::super::{Hwnd, Role};
use super::{BS_DEFPUSHBUTTON, Control, Kind, radio};
use sake_user32_core::control::button::{Act, Around, Gesture, Marked, Press, gesture, point_inside, state_word};
use sake_user32_core::look::Mark;

/// BM_GETCHECK。
pub(super) const BM_GETCHECK: u32 = 0x00F0;
/// BM_SETCHECK。
pub(super) const BM_SETCHECK: u32 = 0x00F1;
/// BM_GETSTATE。
pub(super) const BM_GETSTATE: u32 = 0x00F2;
/// BM_SETSTATE。
pub(super) const BM_SETSTATE: u32 = 0x00F3;
/// BM_SETSTYLE。
pub(crate) const BM_SETSTYLE: u32 = 0x00F4;
/// BM_CLICK。
pub(super) const BM_CLICK: u32 = 0x00F5;
/// BM_SETDONTCLICK (フォーカスを受けても押したことにしない印。押しボタンとチェックボックスはフォーカスで押したことにならない)。
pub(crate) const BM_SETDONTCLICK: u32 = 0x00F8;
/// WM_LBUTTONDBLCLK。
pub(crate) const WM_LBUTTONDBLCLK: u32 = 0x0203;
/// WM_CAPTURECHANGED。
pub(super) const WM_CAPTURECHANGED: u32 = 0x0215;
/// VK_SPACE。
pub(crate) const VK_SPACE: u32 = 0x20;
/// BST_CHECKED。
const BST_CHECKED: u32 = 1;
/// ボタンの処理の名前 (止めたときの文)。
const API: &str = "ControlProc";

/// 押しボタン `hwnd` を既定にするか、既定をやめる (様式の BS_DEFPUSHBUTTON も。壊れていれば何もしない)。
///
/// # 契約
/// - 拒む: 押しボタンでなければ内部の不変条件の違反
/// - 後: 既定の印と様式の BS_DEFPUSHBUTTON が `default` @test(sake::guests dxmenu::the_default_host_matches_windows)
pub(crate) fn set_default(user: &mut User, hwnd: Hwnd, default: bool) -> Result<(), End> {
    let Some(window) = user.window(hwnd.0) else {
        return Ok(());
    };
    let Role::Control(Control { kind: Kind::PushButton { .. }, .. }) = user.roles.of(hwnd) else {
        return Err(state("既定にする押しボタンが無い"));
    };
    let style = Bit { mask: BS_DEFPUSHBUTTON, on: default }.applied(window.style);
    if let Some(window) = user.windows.get_mut(hwnd) {
        window.style = style;
    }
    if let Some(Control { kind: Kind::PushButton { default: slot }, .. }) = user.control_mut(hwnd) {
        *slot = default;
    }
    Ok(())
}

/// ボタン `hwnd` の種類と、押した形と、捕まえ方。
fn button(user: &User, hwnd: Hwnd) -> Result<(Kind, bool, Option<Hold>), End> {
    match user.window(hwnd.0).map(|_| user.roles.of(hwnd)) {
        Some(Role::Control(Control { kind, pressed, hold, .. })) => Ok((kind.clone(), *pressed, *hold)),
        Some(Role::Guest | Role::Derived(_) | Role::Dialog(_) | Role::Screen) | None => Err(state("ボタンのコントロールが無い")),
    }
}

/// ボタンのすること `acts` の段。
///
/// # 契約
/// - 拒む: 親の無いボタンなら内部の不変条件の違反
/// - 後: 順に [`Act`] の段 @test(sake::guests dlgspy::the_default_host_matches_windows)
fn act_steps(user: &User, hwnd: Hwnd, acts: Vec<Act>) -> Result<Vec<Step>, End> {
    let Some(Family::Child { parent, id }) = user.window(hwnd.0).map(|window| window.family) else {
        return Err(state("親の無いボタン"));
    };
    let tell = |message, wparam| Step::tell(hwnd, Words { message, wparam, lparam: 0 });
    let mut steps = Vec::new();
    for act in acts {
        match act {
            Act::Capture(hold) => steps.push(Step::Effect(Effect::Capture { hwnd, hold })),
            Act::Focus => steps.push(Step::Focus(hwnd)),
            Act::SetState(down) => steps.push(tell(BM_SETSTATE, u32::from(down))),
            Act::SetCheck(checked) => steps.push(tell(BM_SETCHECK, u32::from(checked))),
            Act::UncheckOthers => steps.extend(radio::others(user, parent, hwnd)?.into_iter().map(|other| Step::tell(other, Words { message: BM_SETCHECK, wparam: 0, lparam: 0 }))),
            Act::Release => steps.push(Step::Effect(Effect::Release(hwnd))),
            Act::CaptureChanged => steps.push(tell(WM_CAPTURECHANGED, 0)),
            Act::Clicked => steps.push(Step::Send(Send::values(parent, Words { message: WM_COMMAND, wparam: low_word(id), lparam: hwnd.0 }))),
        }
    }
    Ok(steps)
}

/// BM_SETSTYLE: 押しボタンの既定の印を替える。
///
/// # 契約
/// - 拒む: 押しボタンでないか、BS_PUSHBUTTON と BS_DEFPUSHBUTTON の他の様式なら `End`
/// - 後: 様式の下位 16 ビットが `style` になり、`redraw` なら消去と共に描き直しを求める段 @test(sake::guests dlgspy::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut User, Hwnd, u32, bool) -> Result<Vec<Step>, End>)]
fn restyle(user: &mut User, hwnd: Hwnd, style: u32, redraw: bool) -> Result<Vec<Step>, End> {
    let (kind, _, _) = button(user, hwnd)?;
    if !matches!(kind, Kind::PushButton { .. }) || style > BS_DEFPUSHBUTTON {
        return Err(unsupported(API, User32Case::UnmeasuredButtonStyle));
    }
    set_default(user, hwnd, style == BS_DEFPUSHBUTTON)?;
    let steps = if redraw && user.windows.shown(hwnd) { vec![Step::Effect(Effect::Redraw { hwnd, erase: true })] } else { Vec::new() };
    Ok(steps)
}

/// マウスかスペースのキーのメッセージの段。
///
/// # 契約
/// - 拒む: [`gesture`] の拒むもの、他のメッセージの番号なら `End`
/// - 後: [`gesture`] のすることの段 @test(sake::guests ctlinput::the_default_host_matches_windows) @test(sake::guests dlgspy::the_default_host_matches_windows)
fn input_steps(user: &User, hwnd: Hwnd, message: u32, (wparam, lparam): (u32, u32)) -> Result<Vec<Step>, End> {
    let (kind, pressed, hold) = button(user, hwnd)?;
    let window = user.window(hwnd.0).ok_or(state("ボタンのコントロールが無い"))?;
    let (width, height) = window.client().size();
    let inside = point_inside(lparam, sake_geom::Size { width, height });
    let space = wparam == VK_SPACE;
    let moved = match message {
        WM_MOUSEMOVE => Gesture::Move { inside },
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => Gesture::LeftDown { inside },
        WM_LBUTTONUP => Gesture::LeftUp,
        WM_KEYDOWN => Gesture::KeyDown { space },
        WM_KEYUP => Gesture::KeyUp { space },
        _ => return Err(unsupported(API, User32Case::HeldButtonInput)),
    };
    let around = Around { shown: user.windows.shown(hwnd), enabled: window.style & family::WS_DISABLED == 0, captured_elsewhere: user.desktop.capture.is_some_and(|other| other != hwnd) };
    let acts = gesture(&kind, Press { pressed, hold }, around, moved).map_err(|case| unsupported(API, case))?;
    if acts.is_empty() { Ok(Vec::new()) } else { act_steps(user, hwnd, acts) }
}

/// ボタン `hwnd` のメッセージ。
///
/// # 契約
/// - 拒む: BST_CHECKED より大きい BM_SETCHECK、[`restyle`] と [`input_steps`] の拒むもの、見えないボタンの BM_CLICK なら `End`。ボタンでなければ内部の不変条件の違反
/// - 後: モジュールの説明の順の列。BM_GETCHECK は印、BM_GETSTATE は [`state_word`] @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(sake::guests dlgspy::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, (wparam, lparam): (u32, u32)) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let (kind, pressed, hold) = button(ctx.dll(), hwnd)?;
    let checked = match kind {
        Kind::CheckBox { checked, .. } => Some(checked),
        Kind::MessageText | Kind::TextStatic | Kind::ImageStatic { .. } | Kind::IconStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::OwnerButton | Kind::GroupBox | Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::Progress { .. } | Kind::ThemedProgress { .. } | Kind::RichEdit { .. } | Kind::ScrollBar { .. } | Kind::ListBox { .. } => None,
    };
    let steps = match message {
        BM_GETCHECK => return Ok(Reply::Return(u32::from(checked == Some(true)))),
        BM_SETCHECK => {
            if wparam > BST_CHECKED {
                return Err(unsupported(API, User32Case::IndeterminateCheck));
            }
            if matches!(kind, Kind::CheckBox { mark: Mark::Dot, .. }) {
                radio::tab_stop(ctx.dll_mut(), hwnd, wparam == BST_CHECKED)?;
            }
            match checked {
                Some(old) if old != (wparam == BST_CHECKED) => vec![Step::Effect(Effect::Toggle(hwnd)), Step::Repaint(hwnd)],
                Some(_) | None => return Ok(Reply::Return(0)),
            }
        }
        BM_GETSTATE => {
            let focus = ctx.dll().queues.get(&thread).is_some_and(|queue| queue.focus.hwnd() == Some(hwnd));
            return Ok(Reply::Return(state_word(Marked { checked: checked == Some(true), focus }, Press { pressed, hold })));
        }
        BM_SETSTATE => {
            let next = wparam != 0;
            if next == pressed {
                // 形が変わらなければ、押しボタンも最後のエラーを変えずに描き直す (guest/dlgspy.golden の quit.down の WM_MOUSEMOVE)。
                if kind == Kind::OwnerButton { super::owner::repaint(ctx.dll(), hwnd, &kind, super::owner::SELECT) } else if ctx.dll().windows.shown(hwnd) { super::paint::color_steps(ctx.dll(), hwnd, false)? } else { Vec::new() }
            } else {
                let mut steps = vec![Step::Effect(Effect::Press { hwnd, pressed: next })];
                steps.extend(super::owner::repaint(ctx.dll(), hwnd, &kind, super::owner::SELECT));
                steps
            }
        }
        BM_SETSTYLE => restyle(ctx.dll_mut(), hwnd, low_word(wparam), lparam != 0)?,
        WM_SETFOCUS => {
            let mut steps = super::owner::repaint(ctx.dll(), hwnd, &kind, super::owner::FOCUS);
            if hold.is_none() && matches!(kind, Kind::CheckBox { mark: Mark::Dot, checked: false, .. }) {
                steps.push(radio::clicked(ctx.dll(), hwnd)?);
            }
            steps
        }
        WM_KILLFOCUS => {
            let mut steps = super::owner::repaint(ctx.dll(), hwnd, &kind, super::owner::FOCUS);
            if ctx.dll().windows.shown(hwnd) {
                steps.push(Step::Effect(Effect::Redraw { hwnd, erase: false }));
            }
            steps
        }
        BM_CLICK => {
            if !ctx.dll().windows.shown(hwnd) {
                return Err(unsupported(API, User32Case::HiddenButtonClick));
            }
            vec![Step::tell(hwnd, Words { message: WM_LBUTTONDOWN, wparam: 0, lparam: 0 }), Step::tell(hwnd, Words { message: WM_LBUTTONUP, wparam: 0, lparam: 0 })]
        }
        _ => input_steps(ctx.dll(), hwnd, message, (wparam, lparam))?,
    };
    seq::run(ctx, thread, steps, Done::Value(0))
}

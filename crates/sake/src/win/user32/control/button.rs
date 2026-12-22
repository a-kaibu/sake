//! 押しボタンとチェックボックスのメッセージ: 印・押した形・フォーカスと、WM_COMMAND の知らせ。
//!
//! Windows 実機 (guest/ctlpaint.golden) の順:
//! - BM_SETCHECK は印が変わるときだけその場で描き直す。答えは 0。
//! - WM_LBUTTONDOWN は、フォーカスが無ければ移し、マウスを捕まえて押した形で描き直す。WM_LBUTTONUP は押した形をやめて描き直し、
//!   自動のチェックボックスなら印を替えて描き直し、親へ WM_COMMAND (番号、自分) を送る。BM_CLICK はその二つを続けて行う。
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
use super::{Control, Kind};

/// BM_GETCHECK。
pub(super) const BM_GETCHECK: u32 = 0x00F0;
/// BM_SETCHECK。
pub(super) const BM_SETCHECK: u32 = 0x00F1;
/// BM_CLICK。
pub(super) const BM_CLICK: u32 = 0x00F5;
/// WM_LBUTTONDOWN。
pub(super) const WM_LBUTTONDOWN: u32 = 0x0201;
/// WM_LBUTTONUP。
pub(super) const WM_LBUTTONUP: u32 = 0x0202;
/// WM_CAPTURECHANGED。
pub(super) const WM_CAPTURECHANGED: u32 = 0x0215;
/// WM_COMMAND。
const WM_COMMAND: u32 = 0x0111;
/// BST_CHECKED。
const BST_CHECKED: u32 = 1;
/// ボタンの処理の名前 (止めたときの文)。
const API: &str = "ControlProc";

/// ボタン `hwnd` の種類と押した印。
///
/// # 契約
/// - 拒む: コントロールでなければ内部の不変条件の違反
/// - 後: 種類の写しと押した印
/// - 失敗: 何も変えない
fn button(user: &User, hwnd: Hwnd) -> Result<(Kind, bool), End> {
    match user.window(hwnd.0).map(|window| &window.role) {
        Some(Role::Control(Control { kind, pressed, .. })) => Ok((kind.clone(), *pressed)),
        Some(Role::Guest | Role::Derived(_) | Role::Dialog(_) | Role::Screen) | None => Err(state("ボタンのコントロールが無い")),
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
    vec![Step::Refocus(hwnd), Step::Effect(Effect::Capture(hwnd)), Step::Effect(Effect::Press { hwnd, pressed: true }), Step::Repaint(hwnd)]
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
/// - 拒む: BST_CHECKED より大きい BM_SETCHECK、見えないボタンのマウスのメッセージと BM_CLICK なら `End`。ボタンでなければ内部の不変条件の違反
/// - 後: モジュールの説明の順の列。BM_GETCHECK は印 @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始めた後で描く途中で止まる
///
/// 篩型で絞らない: メッセージの番号と引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, (wparam, lparam): (u32, u32)) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let (kind, pressed) = button(ctx.dll(), hwnd)?;
    let checked = match kind {
        Kind::CheckBox { checked, .. } => Some(checked),
        Kind::TextStatic | Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::Progress { .. } | Kind::RichEdit { .. } => None,
    };
    let steps = match message {
        BM_GETCHECK => return Ok(Reply::Return(u32::from(checked == Some(true)))),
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
            if family::shown(ctx.dll(), hwnd) {
                steps.push(Step::Effect(Effect::Invalidate(hwnd)));
            }
            steps
        }
        _ => {
            if !family::shown(ctx.dll(), hwnd) {
                return Err(unsupported(API, User32Case::HiddenButtonClick));
            }
            match message {
                WM_LBUTTONDOWN => press_steps(hwnd),
                BM_CLICK => {
                    let mut steps = press_steps(hwnd);
                    steps.extend(release_steps(ctx.dll(), hwnd, &kind)?);
                    steps
                }
                WM_LBUTTONUP => {
                    let size = ctx.dll().window(hwnd.0).ok_or(state("ボタンのコントロールが無い"))?.client.size();
                    match (pressed, point_inside(lparam, size)) {
                        (true, true) => release_steps(ctx.dll(), hwnd, &kind)?,
                        (false, _) => vec![Step::Effect(Effect::Release(hwnd))],
                        (true, false) => return Err(unsupported(API, User32Case::ButtonReleasedOutside)),
                    }
                }
                _ => return Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
            }
        }
    };
    seq::run(ctx, thread, steps, Done::Value(0))
}

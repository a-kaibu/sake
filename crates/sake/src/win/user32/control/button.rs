//! ボタンのコントロール (押しボタンとチェック ボックス) の状態のメッセージ (BM_*) と、左ボタンでの押下。
//!
//! Windows 実機 (guest/dxmenu.golden): 押すと、マウスを捕まえ、フォーカスを得て (失う側と得る側が描き直す)、押された絵に
//! する。離すと、元の絵に戻し、チェック ボックスは印を替えて描き直し、親へ WM_COMMAND (番号、BN_CLICKED) を送る。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::user32::accel::WM_COMMAND;
use crate::win::user32::input::{WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE};
use crate::win::user32::seq::{self, Done, Effect, Send, Step};
use crate::win::user32::{Family, Hwnd, Role};
use crate::win::{Reply, state};

use super::{BS_DEFPUSHBUTTON, Control, Kind};
use super::repaint;

/// BM_GETCHECK。
pub(in crate::win::user32) const BM_GETCHECK: u32 = 0x00F0;
/// BM_SETCHECK。
pub(in crate::win::user32) const BM_SETCHECK: u32 = 0x00F1;
/// BM_GETSTATE。
pub(in crate::win::user32) const BM_GETSTATE: u32 = 0x00F2;
/// 関数の名前 (扱わない使い方の報告)。
const API: &str = "ControlProc";

/// ボタンの状態の替え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// 押されて見えるか。
    Pressed(bool),
    /// チェック ボックスの印があるか。
    Checked(bool),
    /// 既定の押しボタンか (様式の BS_DEFPUSHBUTTON も)。
    Default(bool),
}

/// `change` が替える欄と、その新しい値。
///
/// # 契約
/// - 拒む: その状態を持たないウィンドウなら `None`
/// - 後: ボタンの種類の、替える欄 @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: なし
const fn slot(role: &mut Role, change: Change) -> Option<(&mut bool, bool)> {
    match (role, change) {
        (Role::Control(Control { kind: Kind::PushButton { pressed, .. } | Kind::CheckBox { pressed, .. }, .. }), Change::Pressed(value)) => Some((pressed, value)),
        (Role::Control(Control { kind: Kind::CheckBox { checked, .. }, .. }), Change::Checked(value)) => Some((checked, value)),
        (Role::Control(Control { kind: Kind::PushButton { default, .. }, .. }), Change::Default(value)) => Some((default, value)),
        (Role::Control(_) | Role::Guest | Role::Dialog(_), Change::Pressed(_) | Change::Checked(_) | Change::Default(_)) => None,
    }
}

/// ボタン `hwnd` の状態を替える (壊れていれば何もしない)。
///
/// # 契約
/// - 拒む: ボタンでないコントロール、印の無い押しボタンの印、押しボタンでないものの既定なら内部の不変条件の違反
/// - 後: 印か押された見かけか既定だけを替えた @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: user.windows
/// - 失敗: 何も変えない
pub(in crate::win::user32) fn change(user: &mut User, hwnd: Hwnd, change: Change) -> Result<(), End> {
    let Some(window) = user.windows.get_mut(&hwnd) else { return Ok(()) };
    let (slot, value) = slot(&mut window.role, change).ok_or(state("状態を替えるボタンが無い"))?;
    *slot = value;
    if let Change::Default(value) = change {
        window.style = window.style & !BS_DEFPUSHBUTTON | if value { BS_DEFPUSHBUTTON } else { 0 };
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

/// 左ボタンを離したとき、または捕まえたままポインタが動いたとき、点 (クライアントの座標の `lparam`) がボタンの中か。
///
/// # 契約
/// - 後: 符号つき 16 ビットの横と縦が、0 以上で大きさ `size` より小さければ真 @kani(user_button_inside)
///
/// 篩型で絞らない: 点はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, (u32, u32)) -> bool)]
pub fn inside(lparam: u32, (width, height): (u32, u32)) -> bool {
    let [x0, x1, y0, y1] = lparam.to_le_bytes();
    let within = |value: i16, room: u32| u32::try_from(value).is_ok_and(|value| value < room);
    within(i16::from_le_bytes([x0, x1]), width) && within(i16::from_le_bytes([y0, y1]), height)
}

/// ボタン `hwnd` のメッセージ。
///
/// # 契約
/// - 拒む: 押しボタンか見えるボタンの BM_SETCHECK、0 と 1 でない印、使えないボタンか他のウィンドウが捕まえている間の押下、押したまま外へ出たポインタなら `End`
/// - 後: BM_GETCHECK は印 (押しボタンは 0)、BM_GETSTATE は [`Shown::bits`]、BM_SETCHECK は印を替えて 0。押下と離しはモジュールの説明の段を送って 0 @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let user = ctx.dll();
    let (window, control) = repaint::control(user, hwnd)?;
    let (checked, pressed) = match control.kind {
        Kind::PushButton { pressed, .. } => (None, pressed),
        Kind::CheckBox { checked, pressed } => (Some(checked), pressed),
        Kind::TextStatic | Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::GroupBox | Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::Progress { .. } | Kind::RichEdit { .. } => {
            return Err(state("ボタンでないコントロール"));
        }
    };
    let focused = user.queues.get(&window.thread).and_then(|queue| queue.focus.hwnd()) == Some(hwnd);
    let shown = Shown { checked, pressed, focused };
    let draw = repaint::redraw_steps(user, hwnd)?;
    let state_step = |change| Step::Effect(Effect::Button { hwnd, change });
    match message {
        BM_GETCHECK => Ok(Reply::Return(u32::from(checked == Some(true)))),
        BM_GETSTATE => Ok(Reply::Return(shown.bits())),
        BM_SETCHECK => {
            let value = match (checked, wparam) {
                (Some(_), 0) => false,
                (Some(_), 1) => true,
                (Some(_) | None, _) => return Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
            };
            // 見えないボタンには描き直す段が無い。見えるボタンの描き直しは測っていない。
            if !draw.is_empty() {
                return Err(unsupported(API, User32Case::VisibleControlRepaint));
            }
            seq::run(ctx, thread, vec![state_step(Change::Checked(value))], Done::Value(0))
        }
        WM_LBUTTONDOWN => {
            if window.style & crate::win::user32::family::WS_DISABLED != 0 || user.desktop.capture.is_some_and(|captured| captured != hwnd) {
                return Err(unsupported(API, User32Case::DisabledButtonPress));
            }
            let mut steps = vec![Step::Effect(Effect::Capture(Some(hwnd))), Step::Focus(hwnd), state_step(Change::Pressed(true))];
            steps.extend(draw);
            seq::run(ctx, thread, steps, Done::Value(0))
        }
        WM_LBUTTONUP | WM_MOUSEMOVE => {
            if user.desktop.capture != Some(hwnd) {
                return Ok(Reply::Return(0));
            }
            if !inside(lparam, window.client.size()) {
                return Err(unsupported(API, User32Case::ButtonDragOutside));
            }
            // 捕まえている間のポインタの動きは、押された見かけのまま描き直す。
            if message == WM_MOUSEMOVE {
                return seq::run(ctx, thread, draw, Done::Value(0));
            }
            let Family::Child { parent, id } = window.family else { return Err(state("親の無いボタン")) };
            let mut steps = vec![state_step(Change::Pressed(false))];
            steps.extend(draw.iter().copied());
            if let Some(checked) = checked {
                steps.push(state_step(Change::Checked(!checked)));
                steps.extend(draw);
            }
            steps.push(Step::Effect(Effect::Capture(None)));
            steps.push(Step::Send(Send::values(parent, WM_COMMAND, id & 0xFFFF, hwnd.0)));
            seq::run(ctx, thread, steps, Done::Value(0))
        }
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}

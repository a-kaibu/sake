//! 子のコントロールを ShowWindow で見せるか隠す。
//!
//! Windows 実機: 親が隠れている間、子に WM_SHOWWINDOW だけを送って WS_VISIBLE を替え、前の WS_VISIBLE を返し (0x18 か 0)、
//! 最後のエラーを変えず、親には何も送らない (808 の guest/editchild.ja-golden の show・hide.again)。WM_INITDIALOG の中の
//! ダイアログ (まだ隠れている) の Edit・RICHEDIT も同じ (808 の guest/richedit.golden の hide.edit・hide.rich。手続きは
//! ホストのものなので WM_SHOWWINDOW はゲストから見えない)。
//!
//! Windows 実機 (CI の Windows Server 2025、guest/sfxpress.golden の show): 見えるダイアログの中の隠れた RICHEDIT を SW_SHOW で
//! 見せると、ダイアログがその所をその場で消して 0 を返し、RICHEDIT は後の WM_PAINT で描く。

use crate::seq::Words;
use crate::{Hwnd, Role, User, Window};
use super::super::family::Family;
use super::super::seq::{Effect, Send, Step};
use super::{Control, Kind, OwnControl};

/// WS_VISIBLE。
const WS_VISIBLE: u32 = 0x1000_0000;
/// WM_SHOWWINDOW。
pub(super) use sake_user32_core::wm::WM_SHOWWINDOW;

/// 見えない親の子のコントロール `hwnd` のウィンドウと親と、フォーカスを持つか。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、コントロールでないか、子でないか、親が見えれば `None`
/// - 後: 上の三つ @test(sake::guests richedit::the_default_host_matches_windows) @test(sake::guests shownfocus::the_default_host_matches_windows)
fn unseen_control(user: &User, hwnd: Hwnd) -> Option<(&Window, Hwnd, bool)> {
    let window = user.window(hwnd.0)?;
    let (Family::Child { parent, .. }, Role::Control(_)) = (window.family, user.roles.of(hwnd)) else { return None };
    let focused = user.queues.slots().iter().any(|(_, queue)| queue.focus.hwnd() == Some(hwnd));
    (!user.windows.shown(parent)).then_some((window, parent, focused))
}

/// 見えない親の子で、フォーカスを持たないコントロール `hwnd` のウィンドウ ([`super::remove::removable`] の測った形の条件)。
///
/// # 契約
/// - 拒む: [`unseen_control`] の形でないか、フォーカスを持てば `None`
/// - 後: そのウィンドウ @test(sake::guests richedit::the_default_host_matches_windows)
#[must_use]
pub(crate) fn quiet_child(user: &User, hwnd: Hwnd) -> Option<&Window> {
    unseen_control(user, hwnd).and_then(|(window, _, focused)| (!focused).then_some(window))
}

/// 見えない親の子のコントロール `hwnd` を見せる (`show`) か隠すときの、前に WS_VISIBLE だったかと送る列。フォーカスのある
/// ボタンは、隠すとフォーカスが親へ移る (guest/shownfocus.golden)。
///
/// # 契約
/// - 拒む: [`unseen_control`] の形でないか、フォーカスを持つボタンでないコントロールなら `None`
/// - 後: 前と同じなら空の列、違えば WM_SHOWWINDOW を送ってから WS_VISIBLE を替え、フォーカスのあるものを隠すなら親へフォーカスを移す列 @test(sake::guests richedit::the_default_host_matches_windows) @test(sake::guests editchild::the_default_host_matches_windows) @test(sake::guests shownfocus::the_default_host_matches_windows)
#[must_use]
pub(crate) fn change(user: &User, hwnd: Hwnd, show: bool) -> Option<(bool, Vec<Step>)> {
    let (window, parent, focused) = unseen_control(user, hwnd)?;
    let button = matches!(user.roles.of(hwnd), Role::Control(Control { kind: Kind::PushButton { .. } | Kind::OwnerButton, .. }));
    if focused && !button {
        return None;
    }
    let was = window.style & WS_VISIBLE != 0;
    let mut steps = Vec::new();
    if was != show {
        steps.push(Step::Send(Send::values(hwnd, Words { message: WM_SHOWWINDOW, wparam: u32::from(show), lparam: 0 })));
        steps.push(Step::Effect(if show { Effect::ShowChild(hwnd) } else { Effect::HideChild(hwnd) }));
        steps.extend((focused && !show).then_some(Step::Focus(parent)));
    }
    Some((was, steps))
}

/// 見える親の中で出し入れを測った種類 (押しボタンと文字の Static。guest/shownctl.golden)。
///
/// # 契約
/// - 後: 押しボタンか文字の Static なら真 @test(sake::guests shownctl::the_default_host_matches_windows)
pub(super) const fn repainted(kind: &Kind) -> bool {
    matches!(kind, Kind::PushButton { .. } | Kind::OwnerButton | Kind::TextStatic)
}

/// 見える親 `parent` の中の子 `hwnd` (長方形 `rect`) を見せる (`show`) か隠す段: WS_VISIBLE を替え、親の下を描き直す。
///
/// # 契約
/// - 後: 上のとおりの段 @test(sake::guests shownctl::the_default_host_matches_windows) @test(sake::guests sfxpress::the_default_host_matches_windows)
pub(super) fn repaint_under(hwnd: Hwnd, parent: Hwnd, rect: crate::Rect, show: bool) -> Vec<Step> {
    vec![
        Step::Effect(if show { Effect::ShowChild(hwnd) } else { Effect::HideChild(hwnd) }),
        Step::Effect(Effect::Uncover { hwnd: parent, rect }),
        super::super::child::erase(parent),
        Step::Effect(Effect::Present(hwnd)),
    ]
}

/// 見える親の中の押しボタンか文字の Static を、フォーカスを持たないときに出し入れする段と、前の WS_VISIBLE。
///
/// # 契約
/// - 拒む: コントロールでない、見えない親の中、描き直しを測っていない種類、見え方の変わるフォーカスのあるもの、WS_CLIPCHILDREN の親なら `None`
/// - 後: 変わらなければ空の段。他は [`repaint_under`] @test(sake::guests shownctl::the_default_host_matches_windows) @test(sake::guests sheetwizard::the_default_host_matches_windows)
#[must_use]
pub(crate) fn change_shown(user: &User, hwnd: Hwnd, show: bool) -> Option<(bool, Vec<Step>)> {
    let window = user.window(hwnd.0)?;
    let (Family::Child { parent, .. }, Role::Control(control)) = (window.family, user.roles.of(hwnd)) else { return None };
    let focused = user.queues.slots().iter().any(|(_, queue)| queue.focus.hwnd() == Some(hwnd));
    let was = window.style & WS_VISIBLE != 0;
    // 見え方が変わらなければ、焦点があっても何も送らない。
    if !repainted(&control.kind) || (focused && was != show) || !user.windows.shown(parent) || super::super::child::clips_children(user, parent) {
        return None;
    }
    let steps = if was == show { Vec::new() } else { repaint_under(hwnd, parent, window.window, show) };
    Some((was, steps))
}

/// 見える親の中の、フォーカスのある押しボタンを隠す段: 親の下を描き直してから、フォーカスを親へ移す (Windows 実機
/// guest/hidefocus.golden)。
///
/// # 契約
/// - 拒む: 見える親の中の、WS_VISIBLE で、フォーカスのある押しボタンでないか、WS_CLIPCHILDREN の親なら `None`
/// - 後: [`repaint_under`] と、親へのフォーカスの移し @test(sake::guests hidefocus::the_default_host_matches_windows)
#[must_use]
fn hide_focused(user: &User, hwnd: Hwnd) -> Option<Vec<Step>> {
    let window = user.window(hwnd.0)?;
    let (Family::Child { parent, .. }, Role::Control(Control { kind: Kind::PushButton { .. }, .. })) = (window.family, user.roles.of(hwnd)) else { return None };
    let focused = user.queues.slots().iter().any(|(_, queue)| queue.focus.hwnd() == Some(hwnd));
    if !focused || window.style & WS_VISIBLE == 0 || !user.windows.shown(parent) || super::super::child::clips_children(user, parent) {
        return None;
    }
    let mut steps = repaint_under(hwnd, parent, window.window, false);
    steps.push(Step::Focus(parent));
    Some(steps)
}

/// ShowWindow で子のコントロール `hwnd` を見せる (`show`) か隠すときの、測った形の段と前の WS_VISIBLE。
///
/// # 契約
/// - 拒む: [`change`]・[`change_shown`]・[`hide_focused`] のどれの形でもなければ `None`
/// - 後: その形の答え @test(sake::guests shownctl::the_default_host_matches_windows) @test(sake::guests hidefocus::the_default_host_matches_windows)
#[must_use]
pub(crate) fn shows(user: &User, hwnd: Hwnd, show: bool) -> Option<(bool, Vec<Step>)> {
    change(user, hwnd, show).or_else(|| change_shown(user, hwnd, show)).or_else(|| (!show).then(|| hide_focused(user, hwnd).map(|steps| (true, steps))).flatten())
}

/// 隠れたコントロール `control` を、見えるダイアログの中で見せる段。
///
/// # 契約
/// - 拒む: 測った形 (見える親の、隠れた RICHEDIT) でなければ `None`
/// - 後: 見えるものにし、親がその所を消し、後で WM_PAINT で描く段 @test(sake::guests sfxpress::the_default_host_matches_windows)
#[must_use]
pub(crate) fn show_steps(user: &User, control: OwnControl) -> Option<Vec<Step>> {
    let hwnd = control.hwnd();
    let window = user.window(hwnd.0)?;
    let Family::Child { parent, .. } = window.family else { return None };
    let measured = !window.visible() && user.windows.shown(parent) && !super::super::child::clips_children(user, parent)
        && matches!(user.roles.of(hwnd), Role::Control(Control { kind: Kind::RichEdit { .. }, .. }));
    measured.then(|| vec![Step::Effect(Effect::ShowChild(hwnd)), Step::Effect(Effect::Uncover { hwnd: parent, rect: window.window }), super::super::child::erase(parent), Step::Effect(Effect::Present(hwnd))])
}

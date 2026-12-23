//! 子のコントロールを ShowWindow で見せるか隠す。
//!
//! Windows 実機: 親が隠れている間、子に WM_SHOWWINDOW だけを送って WS_VISIBLE を替え、前の WS_VISIBLE を返し (0x18 か 0)、
//! 最後のエラーを変えず、親には何も送らない (808 の guest/editchild.ja-golden の show・hide.again)。WM_INITDIALOG の中の
//! ダイアログ (まだ隠れている) の Edit・RICHEDIT も同じ (808 の guest/richedit.golden の hide.edit・hide.rich。手続きは
//! ホストのものなので WM_SHOWWINDOW はゲストから見えない)。
//!
//! Windows 実機 (CI の Windows Server 2025、guest/sfxpress.golden の show): 見えるダイアログの中の隠れた RICHEDIT を SW_SHOW で
//! 見せると、ダイアログがその所をその場で消して 0 を返し、RICHEDIT は後の WM_PAINT で描く。

use crate::win::user32::{Hwnd, Role, User, Window};
use super::super::family::{self, Family};
use super::super::seq::{Effect, Send, Step};
use super::{Control, Kind, OwnControl};

/// WS_VISIBLE。
const WS_VISIBLE: u32 = 0x1000_0000;
/// WM_SHOWWINDOW。
pub(super) const WM_SHOWWINDOW: u32 = 0x0018;

/// 見えない親の子で、フォーカスを持たないコントロール `hwnd` のウィンドウ ([`change`] と [`super::remove::removable`] の
/// 測った形の共通の条件)。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、コントロールでないか、子でないか、親が見えるか、フォーカスを持てば `None`
/// - 後: そのウィンドウ @test(sake::guests richedit::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(&User, Hwnd) -> Option<&Window>)]
pub(in crate::win::user32) fn quiet_child(user: &User, hwnd: Hwnd) -> Option<&Window> {
    let window = user.window(hwnd.0)?;
    let (Family::Child { parent, .. }, Role::Control(_)) = (window.family, &window.role) else { return None };
    (!family::shown(user, parent) && user.queues.slots().iter().all(|(_, queue)| queue.focus.hwnd() != Some(hwnd))).then_some(window)
}

/// 見えない親の子のコントロール `hwnd` を見せる (`show`) か隠すときの、前に WS_VISIBLE だったかと送る列。
///
/// # 契約
/// - 拒む: [`quiet_child`] の形でなければ `None`
/// - 後: 前と同じなら空の列、違えば WM_SHOWWINDOW を送ってから WS_VISIBLE を替える列 @test(sake::guests richedit::the_default_host_matches_windows) @test(sake::guests editchild::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(&User, Hwnd, bool) -> Option<(bool, Vec<Step>)>)]
pub(in crate::win::user32) fn change(user: &User, hwnd: Hwnd, show: bool) -> Option<(bool, Vec<Step>)> {
    let was = quiet_child(user, hwnd)?.style & WS_VISIBLE != 0;
    let steps = if was == show {
        Vec::new()
    } else {
        vec![Step::Send(Send::values(hwnd, WM_SHOWWINDOW, u32::from(show), 0)), Step::Effect(if show { Effect::ShowChild(hwnd) } else { Effect::HideChild(hwnd) })]
    };
    Some((was, steps))
}

/// 隠れたコントロール `control` を、見えるダイアログの中で見せる段。
///
/// # 契約
/// - 拒む: 測った形 (見える親の、隠れた RICHEDIT) でなければ `None`
/// - 後: 見えるものにし、親がその所を消し、後で WM_PAINT で描く段 @test(sake::guests sfxpress::the_default_host_matches_windows)
#[must_use]
pub(in crate::win::user32) fn show_steps(user: &User, control: OwnControl) -> Option<Vec<Step>> {
    let hwnd = control.hwnd();
    let window = user.window(hwnd.0)?;
    let Family::Child { parent, .. } = window.family else { return None };
    let measured = !window.visible && family::shown(user, parent) && !super::super::child::clips_children(user, parent)
        && matches!(window.role, Role::Control(Control { kind: Kind::RichEdit { .. }, .. }));
    measured.then(|| vec![Step::Effect(Effect::ShowChild(hwnd)), Step::Effect(Effect::Uncover { hwnd: parent, rect: window.window }), super::super::child::erase(parent), Step::Effect(Effect::Present(hwnd))])
}

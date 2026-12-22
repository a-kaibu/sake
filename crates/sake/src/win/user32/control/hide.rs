//! ダイアログの中のコントロールを ShowWindow で隠す・見せる。
//!
//! Windows 実機 (808、guest/richedit.golden の hide.edit・hide.rich): WM_INITDIALOG の中 (ダイアログはまだ隠れている) で
//! WS_VISIBLE のコントロール (Edit・RICHEDIT) を隠すと、前は WS_VISIBLE だったとして 0x18 を返し、最後のエラーを変えず、
//! ダイアログの手続きには何も送らない。その後の IsWindowVisible は偽。コントロールの手続きはホストのものなので、
//! コントロール自身への WM_SHOWWINDOW・WM_WINDOWPOS* はゲストからは見えない。
//!
//! Windows 実機 (CI の Windows Server 2025、guest/sfxpress.golden の show): 見えるダイアログの中の隠れた RICHEDIT を SW_SHOW で
//! 見せると、ダイアログがその所をその場で消して 0 を返し、RICHEDIT は後の WM_PAINT で描く。

use crate::end::End;
use crate::win::state;
use crate::win::user32::{User, Window};
use crate::win::ctx::Ctx;
use super::super::family::{self, Family};
use super::super::seq::{Effect, Step};
use super::super::Role;
use super::{Control, Kind, OwnControl};

/// WS_VISIBLE。
const WS_VISIBLE: u32 = 0x1000_0000;

/// 見えない親の子で、フォーカスを持たないコントロール `control` のウィンドウ ([`hideable`] と [`super::remove::removable`] の
/// 測った形の共通の条件)。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、子でないか、親が見えるか、フォーカスを持てば `None`
/// - 後: そのウィンドウ @test(sake::guests richedit::the_default_host_matches_windows)
#[must_use]
pub(in crate::win::user32) fn quiet_child(user: &User, control: OwnControl) -> Option<&Window> {
    let hwnd = control.hwnd();
    let window = user.window(hwnd.0)?;
    let Family::Child { parent, .. } = window.family else { return None };
    (!family::shown(user, parent) && user.queues.slots().iter().all(|(_, queue)| queue.focus.hwnd() != Some(hwnd))).then_some(window)
}

/// コントロール `control` を隠せるか: WS_VISIBLE で、親が見えず、フォーカスを持たない子なら真。
///
/// # 契約
/// - 拒む: 測った形でなければ偽
/// - 後: 測った形 (見えない親の WS_VISIBLE の子でフォーカスが無い) なら真 @test(sake::guests richedit::the_default_host_matches_windows)
#[must_use]
pub(in crate::win::user32) fn hideable(user: &User, control: OwnControl) -> bool {
    quiet_child(user, control).is_some_and(|window| window.style & WS_VISIBLE != 0)
}

/// [`hideable`] のコントロール `control` を隠す。
///
/// # 契約
/// - 前: [`hideable`] が真 @caller
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: WS_VISIBLE を外して見えないものにし、前は WS_VISIBLE だった印 0x18 を返す。メッセージは送らない @test(sake::guests richedit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<User>, OwnControl, u32) -> Result<u32, End>)]
pub(in crate::win::user32) fn hide(ctx: &mut Ctx<'_, '_, User>, control: OwnControl, was_visible: u32) -> Result<u32, End> {
    let window = ctx.dll_mut().windows.get_mut(&control.hwnd()).ok_or(state("隠すコントロールが無い"))?;
    window.style &= !WS_VISIBLE;
    window.visible = false;
    Ok(was_visible)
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

//! 隠れた持ち主と、その持つ隠れたダイアログの間の活性の移り (同じスレッド、見えるウィンドウは無く、前面は他のアプリ)。
//!
//! Windows 実機 (guest/dlgafter.golden): 最後のエラーを 0 にし、活性の方が非活性になる。WM_WINDOWPOSCHANGING は持たれるダイアログが
//! 先に受け、相手は前面にしないまま活性になって WM_NCACTIVATE (0) と WM_ACTIVATE を受ける。WM_ACTIVATEAPP は届かない。

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;

use super::SWP_OWNER_RAISE;
use crate::family::Family;
use crate::group::{positioning, yield_steps};
use crate::input::api::OTHER_APP_WINDOW;
use crate::input::{self, WM_ACTIVATE, WM_NCACTIVATE};
use crate::seq::{self, Done, Effect, Send, Step, Words};
use crate::{Hwnd, Role, User};

/// 活性を移す組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hidden {
    /// 持ち主の子になった活性のダイアログから、同じ持ち主の持つ隠れたダイアログ `popup` へ。
    FromAdopted { child: Hwnd, popup: Hwnd, owner: Hwnd },
    /// 活性の隠れたダイアログ `popup` から、持ち主 `owner` へ。
    ToOwner { popup: Hwnd, owner: Hwnd },
}

/// 活性のウィンドウから `to` への移りが、測った二つの形のどちらかなら、その組。
///
/// # 契約
/// - 後: 上の形なら組、他は `None` @test(sake::guests dlgafter::the_default_host_matches_windows) @test(sake::guests dlgmade::the_default_host_matches_windows)
pub(crate) fn shape(user: &User, to: Hwnd) -> Option<Hidden> {
    let activation = &user.desktop.activation;
    let from = activation.active().filter(|_| activation.focused() && activation.behind())?;
    if user.windows.values().any(|window| crate::family::listed(window.family) && window.visible()) {
        return None;
    }
    let family = |hwnd: Hwnd| user.window(hwnd.0).map(|window| window.family);
    let dialog = |hwnd: Hwnd| matches!(user.roles.of(hwnd), Role::Dialog(_));
    let shape = match (family(from)?, family(to)?) {
        (Family::Child { parent, .. }, Family::Owned { owner }) if parent == owner && dialog(from) && dialog(to) => Hidden::FromAdopted { child: from, popup: to, owner },
        (Family::Owned { owner }, Family::Top) if owner == to && dialog(from) => Hidden::ToOwner { popup: from, owner },
        _ => return None,
    };
    let owner = match shape {
        Hidden::FromAdopted { owner, .. } | Hidden::ToOwner { owner, .. } => owner,
    };
    user.roles.of(owner).guest_class().then_some(shape)
}

/// 組の活性を移し、終われば `then`。
///
/// # 契約
/// - 後: モジュールの初めの順の列を始める @test(sake::guests dlgafter::the_default_host_matches_windows)
pub(crate) fn start(ctx: &mut Ctx<'_, '_, User>, shape: Hidden, then: Done) -> Result<Reply, End> {
    let (from, to, order) = match shape {
        Hidden::FromAdopted { child, popup, owner } => {
            (child, popup, [positioning(popup, OTHER_APP_WINDOW, input::SWP_ZORDER), positioning(owner, OTHER_APP_WINDOW, SWP_OWNER_RAISE)])
        }
        Hidden::ToOwner { popup, owner } => (popup, owner, [positioning(popup, OTHER_APP_WINDOW, SWP_OWNER_RAISE), positioning(owner, popup.0, input::SWP_ZORDER)]),
    };
    let mut steps = vec![Step::Succeed];
    steps.extend(yield_steps(from, to));
    steps.extend(order);
    steps.extend([
        Step::Effect(Effect::ActivateBehind(to)),
        Step::Send(Send::values(to, Words { message: WM_NCACTIVATE, wparam: 0, lparam: from.0 })),
        Step::Send(Send::values(to, Words { message: WM_ACTIVATE, wparam: 1, lparam: from.0 })),
    ]);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, then)
}

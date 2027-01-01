//! 壊す活性のウィンドウから、残る見えるウィンドウへ活性を移す (Windows 実機 guest/twotop.golden の destroy.active と destroy.next)。

use kome::ThreadId;
use sake::win::End;

use crate::seq::Step;
use crate::{Hwnd, User, family};

/// 壊す活性のウィンドウ `gone` の活性を受け継ぐウィンドウへの段。見える持ち主が無く前面の場合で、前から順で初めの見えるウィンドウを
/// [`crate::input::front::handover`] が扱えれば、その段。他は `None`。
///
/// # 契約
/// - 後: 上の段 @test(sake::guests twotop::the_default_host_matches_windows)
pub(super) fn handover(user: &User, api: &'static str, gone: Hwnd, ours: &impl Fn(ThreadId) -> bool) -> Result<Option<Vec<Step>>, End> {
    let owner_of = |at: Hwnd| user.window(at.0).and_then(|window| family::owner(window.family));
    let seen = |at: Hwnd| user.window(at.0).is_some_and(|window| family::listed(window.family) && window.visible() && ours(window.thread));
    if user.desktop.activation.behind() || owner_of(gone).is_some_and(|owner| user.window(owner.0).is_some_and(crate::Window::visible)) {
        return Ok(None);
    }
    match sake_user32_core::fronting::heir(user.desktop.stack.front_first(), gone, seen, owner_of) {
        Some(next) => crate::input::front::handover(user, api, gone, next),
        None => Ok(None),
    }
}

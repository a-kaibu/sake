//! 壊す活性のウィンドウの活性を外し、残る見えるウィンドウがあれば移す (Windows 実機 guest/twotop.golden の destroy.active と destroy.next)。

use kome::ThreadId;
use sake::end::End;

use sake::win::api::unsupported;
use sake::win::state;
use sake_num::{Absent, OrAbsent};

use crate::cases::User32Case;
use crate::seq::Step;
use crate::{Hwnd, User, family};

/// 壊す活性のウィンドウ `gone` の活性を受け継ぐウィンドウへの段。前面の場合で、見える持ち主があれば持ち主へ戻し ([`crate::input::front::returning`])、無ければ前から順で初めの見えるウィンドウを
/// [`crate::input::front::handover`] が扱えれば、その段。他は `None`。
///
/// # 契約
/// - 後: 上の段 @test(sake::guests twotop::the_default_host_matches_windows) @test(sake::guests childowner::the_default_host_matches_windows)
fn handover(user: &User, api: &'static str, gone: Hwnd, ours: &impl Fn(ThreadId) -> bool) -> Result<Option<Vec<Step>>, End> {
    let owner_of = |at: Hwnd| user.window(at.0).and_then(|window| family::owner(window.family));
    let seen = |at: Hwnd| user.window(at.0).is_some_and(|window| family::listed(window.family) && window.visible() && ours(window.thread));
    if user.desktop.activation.behind() {
        return Ok(None);
    }
    if let Some(owner) = owner_of(gone).filter(|owner| user.window(owner.0).is_some_and(crate::Window::visible)) {
        return crate::input::front::returning(user, api, gone, owner);
    }
    // 前のウィンドウの組では、最後に活性だったウィンドウが受け継ぐ (guest/showowned.golden の lone の破棄)。
    let found = sake_user32_core::fronting::heir(user.desktop.stack.front_first(), gone, seen, owner_of).map(|front| {
        let mut root = front;
        while let Some(owner) = owner_of(root) {
            root = owner;
        }
        Some(user.desktop.popups.last(root)).filter(|last| seen(*last)).absent(Absent::NotFound, front)
    });
    match found {
        Some(next) => crate::input::front::handover(user, api, gone, next),
        None => Ok(None),
    }
}

/// 壊す活性のウィンドウ `hwnd` の活性を外し、非活性にする段。
///
/// # 契約
/// - 拒む: 同じプロセスに大きさ 0 の持ち主の他に見えるウィンドウがあれば、[`super::heir::handover`] の扱う形でなければ `End` (前面でなく、直の持ち主が隠れていて、見えるのが持ち主を辿った先だけのときは扱う)。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 活性を外して、前面なら非活性化の段、前面でなければフォーカスだけを外す段 @test(sake::guests childnest::the_default_host_matches_windows) @test(sake::guests showframed::the_default_host_matches_windows)
pub(super) fn deactivate(user: &mut User, api: &'static str, hwnd: Hwnd, ours: impl Fn(ThreadId) -> bool) -> Result<Vec<Step>, End> {
    let owner = family::owner(user.window(hwnd.0).ok_or(state("壊すウィンドウが無い"))?.family);
    // 他のプロセスの見えるウィンドウは活性を受け継がず、無いときと同じ非活性化をする (Windows 実機 guest/fgchain.c)。
    let mut visible_tops = Vec::new();
    for (other, entry) in &user.windows {
        // 大きさ 0 の持ち主だけが見えて残るとき (Delphi の TApplication。guest/qlieform.golden)、活性は持ち主へ移らない。
        let empty_owner = Some(*other) == owner && entry.window.size() == sake_geom::Size { width: 0, height: 0 };
        if *other != hwnd && !empty_owner && family::listed(entry.family) && entry.visible() {
            visible_tops.push((*other, entry.thread));
        }
    }
    let behind = user.desktop.activation.behind();
    // 隠れた持ち主の上の、前面でない組の持ち主は、見えていても活性を受け継がない (Windows 実機 guest/wizshow.golden の destroy.form)。
    let heirless = behind && owner.is_some_and(|owner| user.window(owner.0).is_some_and(|window| !window.visible()));
    let mut others = false;
    for (other, thread) in visible_tops {
        others |= ours(thread) && !(heirless && crate::group::above(user, hwnd, other));
    }
    if others && let Some(steps) = handover(user, api, hwnd, &ours)? {
        return Ok(steps);
    }
    if others {
        return Err(unsupported(api, User32Case::DestroyActiveWithOthers));
    }
    user.desktop.activation.deactivate();
    // 前面でない活性のウィンドウは、非活性化のメッセージを送らずにフォーカスだけを外す (Windows 実機 guest/showframed.golden)。
    if behind {
        return Ok(vec![Step::DropFocus]);
    }
    Ok(match owner {
        Some(owner) => crate::form::deactivation_steps(hwnd, owner),
        None => crate::input::deactivation_steps(hwnd, crate::input::OTHER_APP_THREAD),
    })
}

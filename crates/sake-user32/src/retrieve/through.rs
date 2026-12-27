//! 当たりを通すウィンドウと、通すと見なしたコントロール ([`super`])。

use kome::ThreadId;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake_user32_core::input::Queued;

use crate::inherited::Inherited;
use crate::{Hwnd, User};

/// 入力 `entry` の点で、マウスを通すと見なしたコントロールの手続きが、どれも差し替えられていないか。
///
/// # 契約
/// - 後: 点を含む、マウスを通す見える兄弟か子が全て元の手続きなら真 @test(sake::guests ctlinput::the_default_host_matches_windows)
pub(super) fn through_is_own(user: &User, entry: &Queued) -> bool {
    for hwnd in user.seen_through(Hwnd(entry.message.hwnd), entry.message.pt) {
        if crate::control::own_control(user, hwnd).is_none() {
            return false;
        }
    }
    true
}

/// タブの見出しの外に当たった入力 (WM_NCHITTEST が HTTRANSPARENT) を、下が親だけなら親宛てにして真を返す。
///
/// Windows 実機 (guest/tabinput.golden の body.down): 親が WM_PARENTNOTIFY と WM_MOUSEACTIVATE 無しに受ける。
///
/// # 契約
/// - 拒む: なし (他の形は偽を返し、呼ぶ側が扱う)
/// - 後: 上の形なら入力の宛先と lParam を親のものにして真 @test(sake::guests tabinput::the_default_host_matches_windows)
pub(super) fn passed(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, entry: &Queued) -> Result<bool, End> {
    let user = ctx.dll();
    let hwnd = Hwnd(entry.message.hwnd);
    if !matches!(user.inherited.get(&hwnd), Some(Inherited::Tab(_))) {
        return Ok(false);
    }
    let Some(parent) = user.parent_of(hwnd).and_then(|parent| Some((parent, user.window(parent.0)?))) else { return Ok(false) };
    let (parent, window) = parent;
    let covered = window.children.iter().any(|child| *child != hwnd && user.window(child.0).is_some_and(|sibling| sibling.visible() && sibling.window.contains(entry.message.pt)));
    if covered {
        return Ok(false);
    }
    let client = window.client();
    let queue = ctx.dll_mut().queues.get_mut(&thread).ok_or(sake::win::state("入力のある待ち行列が無い"))?;
    queue.aim_below(entry.serial, (parent, client));
    Ok(true)
}

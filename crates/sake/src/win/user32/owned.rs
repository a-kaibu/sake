//! 持ち主のあるウィンドウ: 作るときの持ち主の確かめと、持ち主に持たれるウィンドウの探し方。
//!
//! 持ち主を壊すと、持たれるウィンドウが先に壊れる ([`super::destroy::destroy_hidden`])。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use super::family::{listed, owner_of};
use super::frame::Placement;
use super::{Family, Hwnd, Life};

/// 持ち主 `owner` を持つウィンドウの家族の位置。作る間のメッセージは持ち主の無いウィンドウと同じ (Windows 実機 guest/ownedwin.golden)。
///
/// # 契約
/// - 拒む: 隠れた重なるウィンドウでないか、持ち主が無いか、別のスレッドのか、作成か破棄の途中か、子のウィンドウなら `End`
/// - 後: `owner` に持たれるウィンドウの位置 @test(sake::guests ownedwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd, &Placement) -> Result<Family, End>)]
pub(super) fn owned_family(ctx: &Ctx<'_, '_, User>, owner: Hwnd, placement: &Placement) -> Result<Family, End> {
    const API: &str = "CreateWindowExA";
    if !placement.overlapped || placement.visible {
        return Err(unsupported(API, User32Case::OwnedNotHiddenOverlapped));
    }
    let window = ctx.dll().window(owner.0).ok_or(unsupported(API, User32Case::ParentOrOwner))?;
    if window.thread != ctx.at().thread || window.life != Life::Alive || !listed(window.family) {
        return Err(unsupported(API, User32Case::ParentOrOwner));
    }
    Ok(Family::Owned { owner })
}

/// `owner` に持たれるウィンドウの一つ (番号の小さい順の最初)。
///
/// # 契約
/// - 拒む: 持たれるウィンドウが無ければ `None`
/// - 後: 持ち主が `owner` の最初のウィンドウ @test(sake::guests ownedwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Option<Hwnd>)]
pub(super) fn owned_by(user: &User, owner: Hwnd) -> Option<Hwnd> {
    user.windows.iter().find(|(_, window)| owner_of(window.family) == Some(owner)).map(|(hwnd, _)| *hwnd)
}

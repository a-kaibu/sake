//! 見えないダイアログの中のコントロールを DestroyWindow で壊す。
//!
//! Windows 実機 (808、guest/richedit.golden の destroy.edit): WM_INITDIALOG の中 (ダイアログはまだ隠れている) で、テンプレートから
//! 作った Edit (ダイアログが WS_EX_NOPARENTNOTIFY を足した子) を壊すと、TRUE を返し、最後のエラーを変えず (トップレベルの
//! ウィンドウと違って 0 にしない)、ダイアログの手続きには何も送らない。コントロールの手続きはホストのものなので、
//! コントロール自身への WM_DESTROY・WM_NCDESTROY はゲストからは見えない。

use crate::end::End;
use crate::win::state;
use crate::win::user32::User;
use crate::win::ctx::Ctx;
use super::super::family::Family;
use super::super::{Hwnd, Life, Role};
use super::OwnControl;

/// 壊すと親へ WM_PARENTNOTIFY を送るコントロールの、親と番号 (ゲストのクラスのウィンドウの、WS_EX_NOPARENTNOTIFY の無い子。ゲストのクラスの子は [`super::super::child::leave`] が知らせる)。
///
/// # 契約
/// - 拒む: トップレベルのウィンドウ、コントロールでない子、WS_EX_NOPARENTNOTIFY の子、ゲストのクラスでない親の子は `None`
/// - 後: 親と番号 @test(sake::guests bootdlg::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[must_use]
#[flux_rs::spec(fn(&User, Hwnd) -> Option<(Hwnd, u32)>)]
pub(in crate::win::user32) fn notifying(user: &User, hwnd: Hwnd) -> Option<(Hwnd, u32)> {
    let window = user.window(hwnd.0)?;
    let Family::Child { parent, id } = window.family else { return None };
    let guest = user.window(parent.0).is_some_and(|owner| owner.role == Role::Guest);
    (guest && matches!(window.role, Role::Control(_)) && window.ex_style & WS_EX_NOPARENTNOTIFY == 0).then_some((parent, id))
}

/// WS_EX_NOPARENTNOTIFY。
const WS_EX_NOPARENTNOTIFY: u32 = 0x0000_0004;

/// コントロール `control` をメッセージなしで壊せるか: 生きた、子の無い、WS_EX_NOPARENTNOTIFY の、見えない親の子で、
/// フォーカスを持たないなら真。
///
/// # 契約
/// - 拒む: 測った形でなければ偽
/// - 後: 測った形なら真 @test(sake::guests richedit::the_default_host_matches_windows)
#[must_use]
pub(in crate::win::user32) fn removable(user: &User, control: OwnControl) -> bool {
    super::hide::quiet_child(user, control.hwnd())
        .is_some_and(|window| quiet_removal(matches!(window.life, Life::Alive), window.children.is_empty(), window.ex_style))
}

/// 見えない親の子を、メッセージなしで壊せる形か: 生きていて (`alive`)、子が無く (`childless`)、拡張の様式 `ex_style` に
/// WS_EX_NOPARENTNOTIFY がある。
///
/// # 契約
/// - 後: 三つが全て成り立てば真 @kani(control_removal_rule) @test(sake::guests richedit::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを見るだけ)
#[must_use]
#[flux_rs::spec(fn(bool, bool, u32) -> bool)]
pub(super) const fn quiet_removal(alive: bool, childless: bool, ex_style: u32) -> bool {
    alive && childless && ex_style & WS_EX_NOPARENTNOTIFY != 0
}

#[cfg(kani)]
mod proofs;

/// [`removable`] のコントロール `control` を壊す。
///
/// # 契約
/// - 前: [`removable`] が真 @caller
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: ウィンドウを忘れる ([`User::forget`])。メッセージは送らず、最後のエラーは変えない @test(sake::guests richedit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<User>, OwnControl) -> Result<(), End>)]
pub(in crate::win::user32) fn remove(ctx: &mut Ctx<'_, '_, User>, control: OwnControl) -> Result<(), End> {
    ctx.dll_mut().forget(control.hwnd()).map(|_| ()).ok_or(state("壊すコントロールが無い"))
}

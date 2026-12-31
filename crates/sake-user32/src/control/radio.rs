//! ラジオボタンだけの振る舞い (Windows 実機 guest/radio.golden):
//! - BM_SETCHECK は印に合わせて WS_TABSTOP を足すか外す。
//! - 自動のラジオボタンを押し終えると、自分に印を付け、同じ組の他の自動のラジオボタンの印を外す。
//! - 印の無いラジオボタンがマウスやキーを押すのでなくフォーカスを得ると、親へ BN_CLICKED を送る。

use sake_user32_core::control::calc::{Bit, low_word};
use sake::end::End;
use sake::win::state;
use sake_user32_core::look::Mark;
use sake_user32_core::radio::{Member, peers};
use crate::User;
use crate::seq::{Send, Step, Words};
use super::super::accel::WM_COMMAND;
use super::super::family::{self, Family};
use super::super::{Hwnd, Role};
use super::{Control, Kind};

/// WS_GROUP。
const WS_GROUP: u32 = 0x0002_0000;
/// WS_TABSTOP。
const WS_TABSTOP: u32 = 0x0001_0000;

/// 親 `parent` の子 `button` と同じ組の、他の自動のラジオボタン。
///
/// # 契約
/// - 拒む: 親か、親の子の中の `button` が無ければ内部の不変条件の違反
/// - 後: 見えて使える組の子のうち、自動のラジオボタンを [`peers`] の順 @test(sake::guests radio::the_default_host_matches_windows)
pub(super) fn others(user: &User, parent: Hwnd, button: Hwnd) -> Result<Vec<Hwnd>, End> {
    let children = &user.window(parent.0).ok_or(state("ボタンの親が無い"))?.children;
    let at = children.iter().position(|child| *child == button).ok_or(state("ボタンが親の子に無い"))?;
    let members: Vec<Member> = children.iter().map(|child| {
        let style = user.window(child.0).map(|window| window.style);
        Member { starts: style.is_some_and(|style| style & WS_GROUP != 0), reachable: style.is_some_and(|style| style & family::WS_DISABLED == 0) && user.windows.shown(*child) }
    }).collect();
    let automatic = |hwnd: Hwnd| matches!(user.roles.of(hwnd), Role::Control(Control { kind: Kind::CheckBox { automatic: true, mark: Mark::Dot, .. }, .. }));
    Ok(peers(&members, at).into_iter().filter_map(|index| children.get(index).copied()).filter(|child| automatic(*child)).collect())
}

/// BM_SETCHECK で印 `checked` にするラジオボタン `button` の WS_TABSTOP を合わせる。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: WS_TABSTOP は `checked` のときだけ立つ @test(sake::guests radio::the_default_host_matches_windows)
pub(super) fn tab_stop(user: &mut User, button: Hwnd, checked: bool) -> Result<(), End> {
    let window = user.windows.get_mut(button).ok_or(state("ラジオボタンのウィンドウが無い"))?;
    window.style = Bit { mask: WS_TABSTOP, on: checked }.applied(window.style);
    Ok(())
}

/// 印の無いラジオボタン `button` がフォーカスを得たときの、親への BN_CLICKED の段。
///
/// # 契約
/// - 拒む: 親の無いボタンなら内部の不変条件の違反
/// - 後: 親への WM_COMMAND (番号、自分) @test(sake::guests radio::the_default_host_matches_windows)
pub(super) fn clicked(user: &User, button: Hwnd) -> Result<Step, End> {
    let Some(Family::Child { parent, id }) = user.window(button.0).map(|window| window.family) else {
        return Err(state("親の無いボタン"));
    };
    Ok(Step::Send(Send::values(parent, Words { message: WM_COMMAND, wparam: low_word(id), lparam: button.0 })))
}

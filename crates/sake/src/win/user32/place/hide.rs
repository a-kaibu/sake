//! SetWindowPos の SWP_HIDEWINDOW。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::{Hwnd, User, destroy, family};
use crate::win::state;
use crate::win::user32::seq::{self, Done, Effect, Step};

/// SetWindowPos の SWP_HIDEWINDOW (旗 0x97) で隠すと測ったウィンドウか: 子の無いトップレベルの、隠れたウィンドウか、
/// 前面でない活性の見えるウィンドウ (体験版 c02c の Delphi の TApplication。Windows 実機 guest/swphide.golden)。
///
/// # 契約
/// - 拒む: トップレベルでないか子のある、または前面でない活性でない見えるウィンドウは [`User32Case::HideUnmeasured`] @kani(user_hide_case)
/// - 後: 見えれば [`Hiding::Shown`]、隠れていれば [`Hiding::Hidden`] @test(sake::guests swphide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 真偽はどの組でも (比べるだけ)
#[flux_rs::spec(fn(bool, bool, bool) -> Result<Hiding, User32Case>)]
pub(in crate::win::user32) const fn hide_case(lone_top: bool, visible: bool, active_behind: bool) -> Result<Hiding, User32Case> {
    match (lone_top, visible, active_behind) {
        (false, _, _) | (true, true, false) => Err(User32Case::HideUnmeasured),
        (true, true, true) => Ok(Hiding::Shown),
        (true, false, _) => Ok(Hiding::Hidden),
    }
}

/// SetWindowPos の SWP_HIDEWINDOW で隠す形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Hiding {
    /// 見える: WM_WINDOWPOSCHANGING・隠す・WM_WINDOWPOSCHANGED。活性とフォーカスは残す。
    Shown,
    /// 隠れている: WM_WINDOWPOSCHANGING だけ。
    Hidden,
}

/// SetWindowPos(`hwnd`, .., SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW) で隠す。
///
/// # 契約
/// - 拒む: [`hide_case`] の拒むウィンドウは `Unsupported`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 見えれば WM_WINDOWPOSCHANGING (旗 0x97)・隠す・WM_WINDOWPOSCHANGED (旗 0x20001897)、隠れていれば WM_WINDOWPOSCHANGING だけを送って TRUE。活性とフォーカスと最後のエラーは変えない (guest/swphide.golden) @test(sake::guests swphide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Reply, End>)]
pub(super) fn hide(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let at = ctx.at();
    let window = ctx.dll().window(hwnd.0).ok_or(state("確かめたウィンドウが無い"))?;
    let lone_top = family::parent_word(window.family) == 0 && family::first_leaf(ctx.dll(), hwnd).is_none() && family::owned(ctx.dll(), hwnd).is_none();
    let desktop = &ctx.dll().desktop;
    let active_behind = desktop.activation.active() == Some(hwnd) && desktop.activation.behind();
    let case = hide_case(lone_top, window.visible, active_behind).map_err(|case| unsupported("SetWindowPos", case))?;
    let steps = match case {
        Hiding::Shown => {
            let [changing, hidden, changed] = destroy::hiding_steps(hwnd, window.window, false);
            vec![changing, hidden, changed, Step::Effect(Effect::Arranged)]
        }
        Hiding::Hidden => {
            let [changing, ..] = destroy::hiding_steps(hwnd, window.window, false);
            vec![changing]
        }
    };
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

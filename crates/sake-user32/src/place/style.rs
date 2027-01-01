//! SetWindowLongA・SetWindowLongW の様式 (GWL_STYLE) と拡張様式 (GWL_EXSTYLE) の書き換え。

#[cfg(kani)]
mod proofs;

use sake_user32_core::longs::Reach;
use sake_user32_core::tab::TabStyles;
use crate::inherited::Inherited;
use sake_user32_core::restyle::{Change, ExStyles, Standing, StyleRewrite, Tie, child_rewrite, edge_kept, edge_rewrite, ex_style_rewrite, kept_style, style_rewrite};
use sake_user32_core::template::Styles;
use sake_num::{Absent, OrAbsent};
use super::offscreen;
use sake::end::End;
use sake::win::{Reply, state};
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::defproc::{WM_STYLECHANGED, WM_STYLECHANGING};
use crate::family::WS_CHILD;
use crate::seq::{self, Check, Done, Effect, Param, Send, Step};
use crate::{Hwnd, User, Window, caption, create, frame};
use crate::desktop::desktop_rect;

/// SetWindowLongA の GWL_STYLE: WM_STYLECHANGING を送り、様式 ([`kept_style`]) を替え、WM_STYLECHANGED を送る (同じ様式でも送る。Windows 実機)。
/// 題名の欄を除けば、最後のエラーを 0 にし、DWM が枠を描かなくなった知らせの WM_DWMNCRENDERINGCHANGED (0) も投函する
/// (guest/fullpop.golden の style と、その後に取り出したもの)。
///
/// # 契約
/// - 拒む: 後の様式 ([`kept_style`]) が [`style_rewrite`] の拒む様式で [`offscreen::revealable`] でもなければ `End`
/// - 後: WM_STYLECHANGING (前と渡した様式) と WM_STYLECHANGED (前と後の様式) の間に様式を替える (画面の外で準備しているポップアップに WS_VISIBLE を足すなら見せ、見えるウィンドウから外すなら隠す) 列を始め、前の様式を返す (幅 `reach` が LONG_PTR なら符号で伸ばす。Windows 実機 guest/x64longs.golden の style.same)。最後のエラーは、題名の欄を除けば 0 で、他は変えない @test(sake::guests fullpop::the_default_host_matches_windows) @test(sake::guests bgiwin::the_default_host_matches_windows) @test(sake::translated guest::sdlwindow::the_translated_run_matches_windows) @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows) @test(sake::guests restyle::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, (u32, Reach)) -> Result<Reply, End>)]
pub(crate) fn set_style(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, (value, reach): (u32, Reach)) -> Result<Reply, End> {
    let at = ctx.at();
    let window = ctx.dll().window(hwnd.0).ok_or(state("様式を書くウィンドウが無い"))?;
    let old = window.style;
    let kept = kept_style(value, old & WS_CHILD != 0);
    // 隠れた親の中のタブは、後から TCS_BUTTONS を足せる。最後のエラーは ERROR_INVALID_HANDLE (guest/tabown.golden の restyled)。
    let buttoned = TabStyles { old, new: kept }.becomes_buttons() && hidden_tab(ctx.dll(), hwnd, window);
    let mut shows = false;
    let change = if buttoned {
        Effect::Style { hwnd, value: kept }
    } else if offscreen::revealable(desktop_rect(ctx.dll().desktop.screen()), window, ctx.dll().bars.has(hwnd), ctx.dll().caption_icons.of(hwnd), kept) {
        Effect::Reveal(hwnd)
    } else {
        let standing = Standing { visible: window.visible(), menu: ctx.dll().bars.has(hwnd), children: !window.children.is_empty(), tie: tie(ctx.dll(), window) };
        match style_rewrite(Change { old, new: kept }, standing).ok_or(unsupported(api, User32Case::ChangeStyle))? {
            StyleRewrite::Bits => Effect::Style { hwnd, value: kept },
            StyleRewrite::Hide => Effect::HideByStyle(hwnd),
            StyleRewrite::Show => {
                shows = true;
                Effect::Style { hwnd, value: kept }
            }
        }
    };
    let send = |message, new| Step::Send(Send { hwnd, message, wparam: Param::Value(caption::GWL_STYLE), lparam: Param::Style([old, new]), check: Check::Nothing });
    let mut steps = vec![send(WM_STYLECHANGING, value), Step::Effect(change)];
    steps.extend(shows.then_some(Step::Effect(Effect::ShowChild(hwnd))));
    steps.push(send(WM_STYLECHANGED, kept));
    if frame::captioned(old) && !frame::captioned(kept) {
        steps.push(Step::Succeed);
        create::post_rendering(ctx, at.thread, hwnd, false)?;
    }
    steps.extend(buttoned.then_some(Step::Error(WinError::INVALID_HANDLE)));
    let done = match reach {
        Reach::Long => Done::Value(old),
        Reach::LongPtr => Done::LongPtr(old),
    };
    seq::run(ctx, at.thread, steps, done)
}

/// 様式を書き換えるウィンドウの家族の位置。
///
/// # 契約
/// - 後: 持ち主のある最上位、隠れた親の中の子、他 @test(sake::guests restylechild::the_default_host_matches_windows)
fn tie(user: &User, window: &Window) -> Tie {
    match window.family {
        crate::Family::Owned { .. } => Tie::Owned,
        crate::Family::Child { parent, .. } if !user.windows.shown(parent) => Tie::UnseenChild,
        crate::Family::Child { .. } | crate::Family::Top => Tie::Other,
    }
}

/// 隠れた親の中の SysTabControl32 の子か。
fn hidden_tab(user: &User, hwnd: Hwnd, window: &Window) -> bool {
    matches!(window.family, crate::Family::Child { parent, .. } if !user.windows.shown(parent)) && matches!(user.inherited.get(&hwnd), Some(Inherited::Tab(_)))
}

/// ウィンドウの様式を `value` に替え、拡張の様式を合わせる ([`edge_kept`])。
///
/// # 契約
/// - 後: 様式は `value`、拡張の様式は [`edge_kept`] @test(sake::guests fullpop::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Window, u32))]
pub(crate) const fn restyle(window: &mut Window, value: u32) {
    window.style = value;
    window.ex_style = edge_kept(Styles { style: value, ex_style: window.ex_style });
}

/// SetWindowLongA の GWL_EXSTYLE: WM_STYLECHANGING (後の様式は渡した値) と WM_STYLECHANGED (後の様式は変わった後の値) を送る。
///
/// # 契約
/// - 拒む: [`child_rewrite`] と [`ex_style_rewrite`] の拒む形なら `End`
/// - 後: 上の列 (GWL_EXSTYLE、前と後の拡張様式) を始め、前の拡張様式を返す。最後のエラーは変えない @test(sake::guests ownedform::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, u32) -> Result<Reply, End>)]
pub(crate) fn set_ex_style(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, value: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let old = ctx.dll().window(hwnd.0).map(|window| window.ex_style).absent(Absent::NotFound, 0);
    let change = Change { old, new: value };
    let unseen = ctx.dll().window(hwnd.0).and_then(|window| unseen_child(ctx.dll(), window));
    let edged = unseen.and_then(|_| edge_rewrite(change));
    let childed = || ctx.dll().window(hwnd.0).and_then(|window| child_rewrite(change, window.style));
    let ExStyles { told, stored } = edged.or_else(childed).or_else(|| ex_style_rewrite(change)).ok_or(unsupported(api, User32Case::RewriteExtendedStyle))?;
    let send = |message, after| Step::Send(Send { hwnd, message, wparam: Param::Value(caption::GWL_EXSTYLE), lparam: Param::Style([old, after]), check: Check::Nothing });
    let mut steps = vec![send(WM_STYLECHANGING, value), Step::Effect(Effect::ExStyle { hwnd, value: stored }), send(WM_STYLECHANGED, told)];
    match edged.and(unseen) {
        Some(Unseen::Bare) => steps.push(Step::Error(WinError::INVALID_HANDLE)),
        Some(Unseen::Barred) if old != value && ctx.dll_mut().scrolls.edge_barred() => steps.push(Step::Succeed),
        Some(Unseen::Barred) | None => {}
    }
    seq::run(ctx, at.thread, steps, Done::Value(old))
}

/// 縁の付け外しを測った、隠れた親の中の子の形。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unseen {
    /// スクロールバーの様式が無い。最後のエラーは ERROR_INVALID_HANDLE になる。
    Bare,
    /// スクロールバーの様式がある。最後のエラーは、プロセスの初めの一度だけ 0 になる ([`Scrolls::edge_barred`](sake_user32_core::scroll::Scrolls::edge_barred))。
    Barred,
}

/// ウィンドウ `window` の [`Unseen`] の形。隠れた親の中の子でなければ `None`。
///
/// # 契約
/// - 後: 上の形 @test(sake::guests exedge::the_default_host_matches_windows)
fn unseen_child(user: &User, window: &Window) -> Option<Unseen> {
    let crate::Family::Child { parent, .. } = window.family else {
        return None;
    };
    if user.windows.shown(parent) {
        return None;
    }
    let bare = sake_user32_core::styles::without_bars(window.style) == window.style;
    Some(if bare { Unseen::Bare } else { Unseen::Barred })
}

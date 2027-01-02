//! 持ち主つきの題名の欄のある重なるウィンドウ (Delphi のフォーム) を見せる・壊すときの、持ち主も受けるメッセージ。
//!
//! Windows 実機 (808、guest/ownedform.golden・ownedtool.golden。他に活性のウィンドウは無く、持ち主は隠れている) と
//! qlieform.golden (大きさの無い持ち主が見えている) の
//! ShowWindow(SW_SHOWNORMAL) の順: フォームへ WM_SHOWWINDOW と WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、最後のエラーを 0 に、持ち主へ
//! 並べ替えの WM_WINDOWPOSCHANGING、フォームへ Z 順の WM_WINDOWPOSCHANGING、もう一度持ち主へ同じもの、フォームと持ち主へ
//! WM_ACTIVATEAPP、フォームへ WM_NCACTIVATE・WM_ACTIVATE・フォーカス・WM_NCPAINT・WM_ERASEBKGND・WM_WINDOWPOSCHANGED・WM_SIZE・WM_MOVE。

#[cfg(kani)]
mod proofs;

use sake_user32_core::control::calc::size_word;
use crate::seq::Words;
use sake::end::End;
use sake::win::api::{TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::{Reply, state};
use super::api::{WM_MOVE, WM_SIZE};
use super::input::{self, OTHER_APP_THREAD, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, point_lparam};
use super::input::api::OTHER_APP_WINDOW;
use super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::family::WS_CHILD;
use super::{Hwnd, Point, Role, family, frame};

/// WM_SHOWWINDOW・WM_NCPAINT・WM_ERASEBKGND。
use sake_user32_core::wm::WM_SHOWWINDOW;
use sake_user32_core::wm::WM_NCPAINT;
use sake_user32_core::wm::WM_ERASEBKGND;
/// 見せる WM_WINDOWPOSCHANGING の旗 (SWP_SHOWWINDOW | SWP_NOSIZE | SWP_NOMOVE)。
const SWP_SHOW: u32 = 0x0043;
/// 持ち主を並べ替える WM_WINDOWPOSCHANGING の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE)。
const SWP_OWNER: u32 = 0x0013;
/// 位置も大きさも変えずに前へ出す SetWindowPos の旗 (SWP_NOSIZE | SWP_NOMOVE)。
pub(super) const FRONT: u32 = 0x0003;
/// 見せ終えた WM_WINDOWPOSCHANGED の旗 (Windows 実機)。
const SWP_SHOWN: u32 = 0x1000_1847;

/// 持ち主のある枠つきのウィンドウの、測った形か (`pending` は WM_SIZE と WM_MOVE をまだ送っていないか、`others` は見える持ち主の
/// 他にも見えるウィンドウがあるか)。
///
/// # 契約
/// - 拒む: 題名の欄が無いかポップアップか子の様式、WM_SIZE と WM_MOVE を送った後、持ち主の他に見えるウィンドウがあるなら、その場合 @kani(user_show_owned_case)
/// - 後: 測った形なら `Ok(())`
const fn owned_case(style: u32, pending: bool, others: bool) -> Result<(), User32Case> {
    if !frame::captioned(style) || style & (frame::WS_POPUP | WS_CHILD) != 0 {
        return Err(User32Case::ShowOwnedOtherStyle);
    }
    if !pending {
        return Err(User32Case::ShowFramedAfterSizeMove);
    }
    if others {
        return Err(User32Case::ShowOwnedAmongVisible);
    }
    Ok(())
}

/// 活性の持ち主 `owner` の上に、WS_VISIBLE で作ったポップアップ `popup` を見せて活性にする段 (作る列の後。Windows 実機
/// guest/showpopup.golden・childowner.golden)。幅が無ければ枠も背景も描かない。
///
/// # 契約
/// - 拒む: アプリが前面でないか、持ち主が活性でないか、持ち主の持つウィンドウが他にあるか、見える常に手前のウィンドウがあれば、その場合
/// - 後: ポップアップへ WM_SHOWWINDOW と WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、最後のエラーを 0 に、持ち主へ並べ替えの
///   WM_WINDOWPOSCHANGING、持ち主の非活性化、ポップアップと持ち主へもう一度 WM_WINDOWPOSCHANGING、ポップアップの活性化と
///   WM_WINDOWPOSCHANGED @test(sake::guests showpopup::the_default_host_matches_windows) @test(sake::guests childowner::the_default_host_matches_windows) @test(sake::guests showkids::the_default_host_matches_windows)
#[flux_rs::spec(fn(&User, Hwnd, Hwnd) -> Result<Vec<Step>, User32Case>)]
pub(super) fn popup_steps(user: &User, popup: Hwnd, owner: Hwnd) -> Result<Vec<Step>, User32Case> {
    let activation = &user.desktop.activation;
    let siblings = user.windows.iter().any(|(other, window)| *other != popup && family::owner(window.family) == Some(owner));
    if !activation.focused() || activation.behind() || activation.active() != Some(owner) || siblings || input::topmost_shown(user) {
        return Err(User32Case::VisibleUnderOtherForeground);
    }
    let pos = |hwnd, flags| super::group::positioning(hwnd, OTHER_APP_WINDOW, flags);
    let shown = Param::Placed { hwnd: popup, after: OTHER_APP_WINDOW, flags: SWP_SHOWN };
    let mut steps = vec![
        Step::Send(Send::values(popup, Words { message: WM_SHOWWINDOW, wparam: 1, lparam: 0 })),
        pos(popup, SWP_SHOW),
        Step::Succeed,
        pos(owner, SWP_OWNER),
        Step::Effect(Effect::ShowFamily(popup)),
    ];
    steps.extend(super::group::yield_steps(owner, popup));
    steps.extend([pos(popup, FRONT), pos(owner, SWP_OWNER)]);
    steps.extend(input::taken(owner, popup));
    // 幅のあるものは枠と背景を描く (guest/childowner.golden)。
    if user.window(popup.0).is_some_and(|window| window.window.width().is_some_and(|width| width > 0)) {
        steps.extend(super::group::paint_steps(user, popup));
    }
    steps.extend([
        Step::Send(Send { hwnd: popup, message: WM_WINDOWPOSCHANGED, wparam: Param::Value(0), lparam: shown, check: Check::Nothing }),
        Step::Effect(Effect::Arranged),
    ]);
    Ok(steps)
}

/// 持ち主 `owner` のある、隠れたフォーム `form` を ShowWindow(SW_SHOWNORMAL) で見せる。
///
/// # 契約
/// - 拒む: [`owned_case`] の拒む形、活性のウィンドウが無いときの [`shown_child`] の拒む形、前面を取れないとき、[`super::group::active_root`] の拒む活性のウィンドウがあるとき (Windows で測っていない) なら `End`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 活性のウィンドウが無ければ上の順の、同じ組の一番上の持ち主が活性なら [`from_root_steps`] の列を始めて 0 (前は隠れていた) を返す @test(sake::guests wizshow::the_default_host_matches_windows) @test(sake::guests ownedform::the_default_host_matches_windows) @test(sake::guests ownedtool::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd) -> Result<Reply, End>)]
pub(super) fn show(ctx: &mut Ctx<'_, '_, User>, form: Hwnd, owner: Hwnd) -> Result<Reply, End> {
    const API: &str = "ShowWindow";
    let thread = ctx.thread();
    let beside = ctx.dll().window(owner.0).ok_or(state("持ち主が無い"))?.visible();
    let others = beside && ctx.dll().windows.iter().any(|(other, entry)| *other != form && *other != owner && entry.visible() && family::listed(entry.family));
    if !ctx.dll().desktop.activation.focused() {
        return Err(unsupported(API, User32Case::ShowFramedForegroundElsewhere));
    }
    let active = super::group::active_root(ctx, form).map_err(|case| unsupported(API, case))?;
    let child = if active.is_none() { shown_child(ctx.dll(), form).map_err(|case| unsupported(API, case))? } else { None };
    let row = super::menu::init::has_row(ctx.dll(), form);
    let window = ctx.dll().window(form.0).ok_or(state("見せるウィンドウが無い"))?;
    let (style, client) = (window.style, window.client());
    owned_case(style, ctx.dll().marks.size_pending(form), others).map_err(|case| unsupported(API, case))?;
    ctx.dll_mut().marks.set_size_pending(form, false);
    let sake_geom::Size { width, height } = client.size();
    let values = |hwnd, message, wparam, lparam| Step::Send(Send::values(hwnd, Words { message, wparam, lparam }));
    let mut steps = vec![values(form, WM_SHOWWINDOW, 1, 0)];
    let after = if let Some(active) = active {
        steps.extend(from_root_steps(ctx.dll(), form, owner, active));
        owner.0
    } else {
        steps.extend(from_nothing_steps(form, owner, child));
        OTHER_APP_WINDOW
    };
    let shown = Param::Placed { hwnd: form, after, flags: SWP_SHOWN };
    steps.extend([
        Step::Send(Send { hwnd: form, message: WM_WINDOWPOSCHANGED, wparam: Param::Value(0), lparam: shown, check: Check::Nothing }),
        Step::Effect(Effect::Arranged),
    ]);
    steps.extend(row.then(|| super::menu::init::init_step(form)));
    steps.extend([
        values(form, WM_SIZE, super::defproc::SIZE_RESTORED, size_word(sake_geom::Size { width, height })),
        values(form, WM_MOVE, 0, point_lparam(Point { x: client.left, y: client.top })),
    ]);
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 同じ組の一番上の持ち主 `active` が前面でない活性のウィンドウのとき、フォームを見せて活性にする段 (WM_SHOWWINDOW の後から、枠と背景を
/// 描くまで。Windows 実機 guest/wizshow.golden の show)。後ろの窓は隠れた持ち主 `owner` で、最後のエラーは変えない。
///
/// # 契約
/// - 後: WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、見せる、活性の移り、フォームと見える子孫の WM_NCPAINT と WM_ERASEBKGND の段 @test(sake::guests wizshow::the_default_host_matches_windows)
#[flux_rs::spec(fn(&User, Hwnd, Hwnd, Hwnd) -> Vec<Step>)]
fn from_root_steps(user: &User, form: Hwnd, owner: Hwnd, active: Hwnd) -> Vec<Step> {
    use super::group::{paint_steps, positioning, take_steps, yield_steps};
    let mut steps = vec![positioning(form, owner.0, SWP_SHOW), Step::Effect(Effect::ShowFamily(form))];
    steps.extend(yield_steps(active, form));
    steps.push(positioning(form, owner.0, input::SWP_ZORDER));
    steps.extend(take_steps(active, form));
    steps.extend(paint_steps(user, form));
    steps
}

/// 活性のウィンドウが無いとき、フォームを見せて前面にする段 (WM_SHOWWINDOW の後から、枠と背景を描くまで。Windows 実機
/// guest/ownedform.golden)。
///
/// # 契約
/// - 後: このファイルの頭の順の段。見える子 `child` があればフォームの WM_ERASEBKGND の後にその子の WM_NCPAINT と WM_ERASEBKGND @test(sake::guests ownedform::the_default_host_matches_windows) @test(sake::guests formshow::the_default_host_matches_windows)
#[flux_rs::spec(fn(Hwnd, Hwnd, Option<Hwnd>) -> Vec<Step>)]
fn from_nothing_steps(form: Hwnd, owner: Hwnd, child: Option<Hwnd>) -> Vec<Step> {
    let pos = |hwnd, flags| super::group::positioning(hwnd, OTHER_APP_WINDOW, flags);
    let values = |hwnd, message, wparam, lparam| Step::Send(Send::values(hwnd, Words { message, wparam, lparam }));
    let mut steps = vec![
        pos(form, SWP_SHOW),
        Step::Succeed,
        pos(owner, SWP_OWNER),
        Step::Effect(Effect::ShowFamily(form)),
        pos(form, input::SWP_ZORDER),
        pos(owner, SWP_OWNER),
        Step::Effect(Effect::Activate(form)),
        values(form, WM_ACTIVATEAPP, 1, OTHER_APP_THREAD),
        values(owner, WM_ACTIVATEAPP, 1, OTHER_APP_THREAD),
        values(form, WM_NCACTIVATE, 1, 0),
        values(form, WM_ACTIVATE, 1, 0),
        Step::FocusBeforePaint(form),
        Step::Send(Send { hwnd: form, message: WM_NCPAINT, wparam: Param::Value(1), lparam: Param::Value(0), check: Check::FramePainted(form) }),
        Step::Send(Send { hwnd: form, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(form) }),
    ];
    if let Some(child) = child {
        steps.push(values(child, WM_NCPAINT, 1, 0));
        steps.push(Step::Send(Send { hwnd: child, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(child) }));
    }
    steps
}

/// フォーム `form` を見せると一緒に見えるようになる、ゲストのクラスの子。
///
/// # 契約
/// - 拒む: WS_VISIBLE のゲストのクラスの子があって、他にも WS_VISIBLE の子があるか、その子にも子があれば (Windows で描く順を測っていない) その場合
/// - 後: WS_VISIBLE のゲストのクラスの子があればその子 @test(sake::guests formshow::the_default_host_matches_windows)
fn shown_child(user: &User, form: Hwnd) -> Result<Option<Hwnd>, User32Case> {
    let Some(window) = user.windows.get(&form) else { return Ok(None) };
    let (mut shown, mut guest) = (0_usize, None);
    for child in &window.children {
        let Some(state) = user.windows.get(child).filter(|state| state.visible()) else { continue };
        shown = shown.saturating_add(1);
        if *user.roles.of(*child) == Role::Guest && guest.is_none() {
            guest = Some((*child, state.children.is_empty()));
        }
    }
    let Some((child, childless)) = guest else { return Ok(None) };
    if shown != 1 || !childless {
        return Err(User32Case::ShowWithShownChild);
    }
    Ok(Some(child))
}

/// 置く先の一つ前の窓が `after` の WM_WINDOWPOSCHANGING (位置と大きさ `rect`、旗 `flags`) を送る段。
///
/// # 契約
/// - 後: 上の段 @test(sake::guests qlieform::the_default_host_matches_windows)
const fn behind(hwnd: Hwnd, after: u32, rect: [i32; 4], flags: u32) -> Step {
    let place = WindowPos { hwnd, after, rect, flags };
    Step::Send(Send { hwnd, message: WM_WINDOWPOSCHANGING, wparam: Param::Value(0), lparam: Param::Pos(place), check: Check::Nothing })
}

/// SetWindowPos(HWND_TOP, [`FRONT`]) で前へ出せると測った形か: 活性の (`active`) フォームで、持ち主が見え (`beside`)、他に見える
/// ウィンドウが無い (`others` が偽)。
///
/// # 契約
/// - 後: 測った形なら真 @test(sake::guests qlieform::the_default_host_matches_windows) @kani(user_raise_case)
const fn raise_case(active: bool, beside: bool, others: bool) -> bool {
    active && beside && !others
}

/// 持ち主 `owner` のある、もう一番前の活性のフォーム `form` を SetWindowPos(HWND_TOP, [`FRONT`]) で前へ出す。
///
/// # 契約
/// - 拒む: [`raise_case`] の拒む形なら `End`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: フォームへ渡した位置と大きさ `given` の、持ち主へ [`SWP_OWNER`] の WM_WINDOWPOSCHANGING だけを送り、最後のエラーを 0 にして TRUE @test(sake::guests qlieform::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd, [i32; 4]) -> Result<Reply, End>)]
pub(super) fn raise(ctx: &mut Ctx<'_, '_, User>, form: Hwnd, owner: Hwnd, given: [i32; 4]) -> Result<Reply, End> {
    let user = ctx.dll();
    let beside = user.window(owner.0).ok_or(state("持ち主が無い"))?.visible();
    let others = user.windows.iter().any(|(other, entry)| *other != form && *other != owner && entry.visible() && family::listed(entry.family));
    if !raise_case(user.desktop.activation.focused() && user.desktop.activation.active() == Some(form), beside, others) {
        return Err(unsupported("SetWindowPos", User32Case::OtherZOrder));
    }
    let steps = vec![behind(form, OTHER_APP_WINDOW, given, FRONT), Step::Succeed, behind(owner, form.0, [0; 4], SWP_OWNER)];
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 活性のフォーム `form` を非活性にする段: [`input::deactivation_steps`] の、フォームへの WM_ACTIVATEAPP の次に、持ち主 `owner` へも
/// WM_ACTIVATEAPP を送る (Windows 実機 guest/ownedform.golden の destroy.form)。
///
/// # 契約
/// - 後: 上の段 @test(sake::guests ownedform::the_default_host_matches_windows)
pub(super) fn deactivation_steps(form: Hwnd, owner: Hwnd) -> Vec<Step> {
    let mut steps = Vec::new();
    for step in input::deactivation_steps(form, OTHER_APP_THREAD) {
        steps.push(step);
        if step == Step::Send(Send::values(form, Words { message: WM_ACTIVATEAPP, wparam: 0, lparam: OTHER_APP_THREAD })) {
            steps.push(Step::Send(Send::values(owner, Words { message: WM_ACTIVATEAPP, wparam: 0, lparam: OTHER_APP_THREAD })));
        }
    }
    steps
}

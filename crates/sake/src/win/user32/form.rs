//! 持ち主つきの題名の欄のある重なるウィンドウ (Delphi のフォーム) を見せる・壊すときの、持ち主も受けるメッセージ。
//!
//! Windows 実機 (808、guest/ownedform.golden・ownedtool.golden。他に活性のウィンドウは無く、持ち主は隠れている) と
//! qlieform.golden (大きさの無い持ち主が見えている) の
//! ShowWindow(SW_SHOWNORMAL) の順: フォームへ WM_SHOWWINDOW と WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、最後のエラーを 0 に、持ち主へ
//! 並べ替えの WM_WINDOWPOSCHANGING、フォームへ Z 順の WM_WINDOWPOSCHANGING、もう一度持ち主へ同じもの、フォームと持ち主へ
//! WM_ACTIVATEAPP、フォームへ WM_NCACTIVATE・WM_ACTIVATE・フォーカス・WM_NCPAINT・WM_ERASEBKGND・WM_WINDOWPOSCHANGED・WM_SIZE・WM_MOVE。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::{Reply, state};
use super::api::{WM_MOVE, WM_SIZE};
use super::input::{self, OTHER_APP_THREAD, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, point_lparam};
use super::input::api::OTHER_APP_WINDOW;
use super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::family::WS_CHILD;
use super::{Hwnd, Point, Role, family, frame};

/// WM_SHOWWINDOW・WM_NCPAINT・WM_ERASEBKGND。
const WM_SHOWWINDOW: u32 = 0x0018;
const WM_NCPAINT: u32 = 0x0085;
const WM_ERASEBKGND: u32 = 0x0014;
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
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32, bool, bool) -> Result<(), User32Case>)]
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

/// 持ち主 `owner` のある、隠れたフォーム `form` を ShowWindow(SW_SHOWNORMAL) で見せる。
///
/// # 契約
/// - 拒む: [`owned_case`] と [`shown_child`] の拒む形、他のアプリが前面か活性のウィンドウがあるとき (Windows で測っていない) なら `End`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 持ち主が見えるかによらず、上の順の列 (WS_VISIBLE の子があればフォームの WM_ERASEBKGND の後にその子の WM_NCPAINT と WM_ERASEBKGND、メニューの行があれば WM_WINDOWPOSCHANGED の後に WM_UAHINITMENU) を始めて 0 (前は隠れていた) を返す @test(sake::guests qlieform::the_default_host_matches_windows) @test(sake::guests ownedform::the_default_host_matches_windows) @test(sake::guests ownedtool::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — WM_SIZE と WM_MOVE を送ったことにした後で列を始める途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd) -> Result<Reply, End>)]
pub(super) fn show(ctx: &mut Ctx<'_, '_, User>, form: Hwnd, owner: Hwnd) -> Result<Reply, End> {
    const API: &str = "ShowWindow";
    let thread = ctx.thread();
    let beside = ctx.dll().window(owner.0).ok_or(state("持ち主が無い"))?.visible;
    let others = beside && ctx.dll().windows.iter().any(|(other, entry)| *other != form && *other != owner && entry.visible && family::listed(entry.family));
    if !ctx.dll().desktop.activation.focused() || ctx.dll().desktop.activation.active().is_some() {
        return Err(unsupported(API, User32Case::ShowFramedForegroundElsewhere));
    }
    let child = shown_child(ctx.dll(), form).map_err(|case| unsupported(API, case))?;
    let row = ctx.dll().window(form.0).is_some_and(|window| super::menu::init::has_row(ctx.dll(), window));
    let window = ctx.dll_mut().windows.get_mut(&form).ok_or(state("見せるウィンドウが無い"))?;
    owned_case(window.style, window.size_pending, others).map_err(|case| unsupported(API, case))?;
    window.size_pending = false;
    let client = window.client;
    let (width, height) = client.size();
    let pos = |hwnd, flags| behind(hwnd, OTHER_APP_WINDOW, [0; 4], flags);
    let values = |hwnd, message, wparam, lparam| Step::Send(Send::values(hwnd, message, wparam, lparam));
    let shown = Param::Placed { hwnd: form, after: OTHER_APP_WINDOW, flags: SWP_SHOWN };
    let mut steps = vec![
        values(form, WM_SHOWWINDOW, 1, 0),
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
    steps.push(Step::Send(Send { hwnd: form, message: WM_WINDOWPOSCHANGED, wparam: Param::Value(0), lparam: shown, check: Check::Nothing }));
    steps.push(Step::Effect(Effect::Arranged));
    steps.extend(row.then(|| super::menu::init::init_step(form)));
    steps.push(values(form, WM_SIZE, super::defproc::SIZE_RESTORED, (height & 0xFFFF) << 16 | (width & 0xFFFF)));
    steps.push(values(form, WM_MOVE, 0, point_lparam(Point { x: client.left, y: client.top })));
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// フォーム `form` を見せると一緒に見えるようになる、ゲストのクラスの子。
///
/// # 契約
/// - 拒む: WS_VISIBLE のゲストのクラスの子があって、他にも WS_VISIBLE の子があるか、その子にも子があれば (Windows で描く順を測っていない) その場合
/// - 後: WS_VISIBLE のゲストのクラスの子があればその子 @test(sake::guests formshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Result<Option<Hwnd>, User32Case>)]
fn shown_child(user: &User, form: Hwnd) -> Result<Option<Hwnd>, User32Case> {
    let Some(window) = user.windows.get(&form) else { return Ok(None) };
    let visible = |child: &&Hwnd| user.windows.get(child).is_some_and(|state| state.visible);
    let mut guests = window.children.iter().filter(visible).filter(|child| user.windows.get(child).is_some_and(|state| state.role == Role::Guest));
    let Some(&child) = guests.next() else { return Ok(None) };
    let alone = window.children.iter().filter(visible).count() == 1;
    if !alone || user.windows.get(&child).is_some_and(|state| !state.children.is_empty()) {
        return Err(User32Case::ShowWithShownChild);
    }
    Ok(Some(child))
}

/// 置く先の一つ前の窓が `after` の WM_WINDOWPOSCHANGING (位置と大きさ `rect`、旗 `flags`) を送る段。
///
/// # 契約
/// - 後: 上の段 @test(sake::guests qlieform::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形と旗はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, u32, [i32; 4], u32) -> Step)]
const fn behind(hwnd: Hwnd, after: u32, rect: [i32; 4], flags: u32) -> Step {
    let place = WindowPos { hwnd, after, rect, flags };
    Step::Send(Send { hwnd, message: WM_WINDOWPOSCHANGING, wparam: Param::Value(0), lparam: Param::Pos(place), check: Check::Nothing })
}

/// SetWindowPos(HWND_TOP, [`FRONT`]) で前へ出せると測った形か: 活性の (`active`) フォームで、持ち主が見え (`beside`)、他に見える
/// ウィンドウが無い (`others` が偽)。
///
/// # 契約
/// - 後: 測った形なら真 @test(sake::guests qlieform::the_default_host_matches_windows) @kani(user_raise_case)
#[flux_rs::spec(fn(bool, bool, bool) -> bool)]
const fn raise_case(active: bool, beside: bool, others: bool) -> bool {
    active && beside && !others
}

/// 持ち主 `owner` のある、もう一番前の活性のフォーム `form` を SetWindowPos(HWND_TOP, [`FRONT`]) で前へ出す。
///
/// # 契約
/// - 拒む: [`raise_case`] の拒む形なら `End`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: フォームへ渡した位置と大きさ `given` の、持ち主へ [`SWP_OWNER`] の WM_WINDOWPOSCHANGING だけを送り、最後のエラーを 0 にして TRUE @test(sake::guests qlieform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ハンドルと長方形はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd, [i32; 4]) -> Result<Reply, End>)]
pub(super) fn raise(ctx: &mut Ctx<'_, '_, User>, form: Hwnd, owner: Hwnd, given: [i32; 4]) -> Result<Reply, End> {
    let user = ctx.dll();
    let beside = user.window(owner.0).ok_or(state("持ち主が無い"))?.visible;
    let others = user.windows.iter().any(|(other, entry)| *other != form && *other != owner && entry.visible && family::listed(entry.family));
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
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, Hwnd) -> Vec<Step>)]
pub(super) fn deactivation_steps(form: Hwnd, owner: Hwnd) -> Vec<Step> {
    let mut steps = Vec::new();
    for step in input::deactivation_steps(form, OTHER_APP_THREAD) {
        steps.push(step);
        if step == Step::Send(Send::values(form, WM_ACTIVATEAPP, 0, OTHER_APP_THREAD)) {
            steps.push(Step::Send(Send::values(owner, WM_ACTIVATEAPP, 0, OTHER_APP_THREAD)));
        }
    }
    steps
}

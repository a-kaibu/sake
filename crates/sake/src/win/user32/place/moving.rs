//! MoveWindow と、隠れたウィンドウを動かす段。
//!
//! Windows 実機 (guest/movequiet.golden・movewin.golden・flatsb.golden) の決まり:
//! - 負の幅と高さは 0 にしてから始める。
//! - WM_WINDOWPOSCHANGING (SWP_NOZORDER | SWP_NOACTIVATE。描き直しを求めなければ SWP_NOREDRAW も) の既定の処理が WM_GETMINMAXINFO を
//!   送り、答えの範囲 ([`crate::win::user32::frame::tracked`]) に大きさを収める。その後の列は、収めた長方形と、その時の長方形との
//!   違いで決まる ([`super::relocation`])。同じなら何も送らない。
//! - 隠れたウィンドウの後の列の旗は、描き直しを求めても求めなくても同じ。

use super::{HWND_TOP, MOVE_FLAGS, MOVED_HIDDEN, Relocation, SWP_NOREDRAW, WM_NCCALCSIZE, placed, positioning, relocation, sending, spanned, visible};
use crate::end::End;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::family::{Family, WS_CHILD};
use crate::win::user32::frame::{WS_CAPTION, WS_POPUP};
use crate::win::user32::seq::{self, Check, Done, Effect, Param, Step};
use crate::win::user32::{Hwnd, User};
use crate::win::{Reply, state};

/// 測った様式のウィンドウか: 題名の欄があり親の無い (重なる) もの。
///
/// # 契約
/// - 拒む: 題名の欄が無いか、ポップアップか子なら、その場合 @kani(user_move_window_case)
/// - 後: 測った形なら `Ok(())`
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Result<(), User32Case>)]
pub(in crate::win::user32) const fn move_window_case(style: u32) -> Result<(), User32Case> {
    if style & WS_CAPTION != WS_CAPTION || style & (WS_POPUP | WS_CHILD) != 0 {
        return Err(User32Case::MoveOtherStyle);
    }
    Ok(())
}

/// WM_WINDOWPOSCHANGING の旗。
///
/// # 契約
/// - 後: 描き直しを求めれば [`MOVE_FLAGS`]、求めなければ SWP_NOREDRAW も @kani(user_move_flags) @test(sake::guests movequiet::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(bool) -> u32)]
pub(in crate::win::user32) const fn move_flags(repaint: bool) -> u32 {
    if repaint { MOVE_FLAGS } else { MOVE_FLAGS | SWP_NOREDRAW }
}

/// # 契約
/// - 拒む: 無いか、呼んだスレッドのものでないウィンドウ、見えるウィンドウの [`visible::move_visible`] の拒む形、[`move_plain`] の拒む形なら `End`
/// - 後: 負の幅と高さを 0 にし、見えるポップアップと子は [`visible::move_visible`]、他は [`move_plain`] の列を始めて TRUE @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests movequiet::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn move_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, x, y, cx, cy, repaint): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "MoveWindow";
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if window.thread != ctx.at().thread {
        return Err(unsupported(API, User32Case::OtherThreadsWindow));
    }
    let rect = [x.cast_signed(), y.cast_signed(), cx.cast_signed().max(0), cy.cast_signed().max(0)];
    if window.visible && window.style & (WS_POPUP | WS_CHILD) != 0 {
        return visible::move_visible(ctx, hwnd, rect, repaint != 0);
    }
    move_plain(ctx, API, hwnd, rect, repaint != 0)
}

/// 重なるウィンドウを `rect` (左、上、幅、高さ) に置く (MoveWindow と、いつも描き直しを求める SetWindowPos([`MOVE_FLAGS`]) の `api`)。
///
/// # 契約
/// - 拒む: 無いウィンドウ、[`move_window_case`] の拒む形、見えるウィンドウで、活性でないかメニューの行のあるもの、WM_GETMINMAXINFO の答えに収めた長方形が今と違うもの ([`relocated`]) なら `End`
/// - 後: 移す先の長方形を覚えて [`shift_steps`] の列を始めて TRUE。最後のエラーはアイコンを尋ねる段の他は変えない @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests movequiet::the_default_host_matches_windows) @test(sake::guests flatsb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: 番地や長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, [i32; 4], bool) -> Result<Reply, End>)]
pub(super) fn move_plain(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: u32, rect: [i32; 4], repaint: bool) -> Result<Reply, End> {
    let at = ctx.at();
    let window = ctx.dll().window(hwnd).ok_or(unsupported(api, User32Case::MissingWindow))?;
    move_window_case(window.style).map_err(|case| unsupported(api, case))?;
    let handle = Hwnd(hwnd);
    if window.visible {
        if window.menu.is_some() {
            return Err(unsupported(api, User32Case::MoveVisibleOtherWindow));
        }
        if ctx.dll().desktop.activation.active() != Some(handle) {
            return Err(unsupported(api, User32Case::MoveVisibleInactive));
        }
    }
    ctx.dll_mut().placing.insert(handle, spanned(rect));
    seq::run(ctx, at.thread, shift_steps(handle, rect, move_flags(repaint)).to_vec(), Done::Value(TRUE))
}

/// 覚えた移す先へ動かす段。`given` は渡した位置と大きさ、`flags` は渡した旗。
///
/// # 契約
/// - 後: WM_WINDOWPOSCHANGING と、その後で [`relocated`] の列になる段 @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形と旗はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, [i32; 4], u32) -> [Step; 2])]
pub(in crate::win::user32) const fn shift_steps(hwnd: Hwnd, given: [i32; 4], flags: u32) -> [Step; 2] {
    [positioning(hwnd, HWND_TOP, given, flags), Step::Relocate(hwnd)]
}

/// WM_WINDOWPOSCHANGING の後の段 ([`Step::Relocate`] の中身): ウィンドウの今の長方形と、WM_GETMINMAXINFO の答えに収めた移す先との違いから決める。
///
/// # 契約
/// - 拒む: 見えるウィンドウの長方形が変わるなら (測っていない) `End`、移す先を覚えていなければ内部の不変条件の違反
/// - 後: 変わらなければ (か、手続きがウィンドウを壊していれば) 移す先を忘れて空。位置だけなら運ぶ段、大きさが変われば WM_NCCALCSIZE、どちらも WM_WINDOWPOSCHANGED ([`relocation`] の旗) と、最上位のウィンドウなら題名の欄のアイコンを尋ねる段 @test(sake::guests movequiet::the_default_host_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Hwnd) -> Result<Vec<Step>, End>)]
pub(in crate::win::user32) fn relocated(user: &mut User, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let target = *user.placing.get(&hwnd).ok_or(state("移す先の長方形が無い"))?;
    let Some(window) = user.windows.get(&hwnd) else {
        user.placing.remove(&hwnd);
        return Ok(Vec::new());
    };
    let now = window.window;
    let (visible, child) = (window.visible, matches!(window.family, Family::Child { .. }));
    let change = relocation(MOVED_HIDDEN, (now.left, now.top) != (target.left, target.top), now.size() != target.size());
    let mut steps = match change {
        Relocation::Same => {
            user.placing.remove(&hwnd);
            return Ok(Vec::new());
        }
        Relocation::Moved { .. } | Relocation::Sized { .. } if visible => return Err(unsupported("MoveWindow", User32Case::MoveVisibleOtherWindow)),
        Relocation::Moved { placed: flags } => vec![Step::Effect(Effect::Move(hwnd)), placed(hwnd, flags)],
        Relocation::Sized { calc, placed: flags } => {
            vec![sending(hwnd, WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd, after: HWND_TOP, flags: calc }, Check::CalcSize(hwnd)), placed(hwnd, flags)]
        }
    };
    if !child {
        steps.push(Step::AskIcons(hwnd));
    }
    Ok(steps)
}

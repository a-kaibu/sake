//! メニューの行のある隠れたポップアップを、HWND_NOTOPMOST と旗 0 の SetWindowPos で動かす (体験版 4025。guest/swpmenu.golden)。
//!
//! 初めに最後のエラーを 0 にして WM_WINDOWPOSCHANGING (渡した値) を送る。旗に SWP_NOACTIVATE が無いので、隠れたままでも、
//! まだ活性でないウィンドウは Z 順の WM_WINDOWPOSCHANGING と活性化 (WM_ACTIVATEAPP・WM_NCACTIVATE・WM_ACTIVATE・フォーカス) を受ける。
//! 大きさが変われば活性化の前に WM_NCCALCSIZE を、長方形が変われば最後に WM_WINDOWPOSCHANGED (既定の処理が WM_MOVE と WM_SIZE を
//! 送る) とメニューの行の WM_UAHINITMENU を送る。活性のウィンドウの長方形が変わらなければ WM_WINDOWPOSCHANGING だけを送る。

use super::super::frame::{WS_CAPTION, WS_POPUP};
use super::super::input::api::OTHER_APP_WINDOW;
use super::super::input::{OTHER_APP_THREAD, SWP_ZORDER, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::menu::{INIT_RESULT, WM_UAHINITMENU};
use super::super::seq::{self, Check, Done, Effect, Param, SWP_NOCLIENTMOVE, SWP_NOCLIENTSIZE, Send, Step, WindowPos};
use super::super::{Hwnd, Rect, User};
use super::{SWP_NOMOVE, SWP_NOREDRAW, SWP_NOSIZE, SWP_NOZORDER, WM_NCCALCSIZE, WS_CHILD};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;

/// 動かすウィンドウの活性。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Standing {
    /// もう活性。
    Active,
    /// どのウィンドウも活性でなく、アプリはフォーカスを取れる。
    Unclaimed,
    /// 他のウィンドウが活性か、ホストのウィンドウがフォーカスを持たない。
    Elsewhere,
}

/// 隠れたウィンドウの動かし方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum HiddenMove {
    /// 今の長方形と同じ。
    Same,
    /// 長方形が変わる。
    Placed {
        /// 位置が変わる。
        moved: bool,
        /// 大きさが変わる。
        sized: bool,
        /// 活性にする。
        activates: bool,
    },
}

impl HiddenMove {
    /// WM_WINDOWPOSCHANGED の旗: 変わらないものの印に、隠れているので SWP_NOREDRAW、Z 順が変わらない (活性にしない) なら SWP_NOZORDER。
    ///
    /// # 契約
    /// - 後: 上の旗。長方形が変わらなければ `None` @kani(user_hidden_move) @test(sake::guests swpmenu::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 真偽の組だけ
    #[flux_rs::spec(fn(Self) -> Option<u32>)]
    pub(in crate::win::user32) const fn changed_flags(self) -> Option<u32> {
        match self {
            Self::Same => None,
            Self::Placed { moved, sized, activates } => {
                let still = if moved { 0 } else { SWP_NOMOVE | SWP_NOCLIENTMOVE };
                let kept = if sized { 0 } else { SWP_NOSIZE | SWP_NOCLIENTSIZE };
                let order = if activates { 0 } else { SWP_NOZORDER };
                Some(SWP_NOREDRAW | still | kept | order)
            }
        }
    }
}

/// 長方形 `from` のウィンドウを `to` へ動かす形。測ったのは、題名の欄とメニューの行 (`menu`) のある隠れた (`visible` が偽)
/// ポップアップを、活性にしながら位置と大きさの両方を変えるか、活性のまま置く形。
///
/// # 契約
/// - 拒む: 見えるウィンドウ、メニューの行の無いか題名の欄の無いかポップアップでないウィンドウ、他のウィンドウが活性のとき、活性にしながら位置か大きさを変えない形なら、その場合 @kani(user_hidden_move)
/// - 後: 上の形 @kani(user_hidden_move)
///
/// 篩型で絞らない: 様式と長方形はどの値でも (比べるだけ)
#[flux_rs::spec(fn(bool, u32, bool, Standing, Rect, Rect) -> Result<HiddenMove, User32Case>)]
pub(in crate::win::user32) const fn hidden_move(visible: bool, style: u32, menu: bool, standing: Standing, from: Rect, to: Rect) -> Result<HiddenMove, User32Case> {
    if visible {
        return Err(User32Case::ReplaceVisible);
    }
    if !menu || style & WS_CAPTION != WS_CAPTION || style & (WS_POPUP | WS_CHILD) != WS_POPUP {
        return Err(User32Case::ReplaceOtherStyle);
    }
    let moved = from.left != to.left || from.top != to.top;
    let sized = from.right.wrapping_sub(from.left) != to.right.wrapping_sub(to.left) || from.bottom.wrapping_sub(from.top) != to.bottom.wrapping_sub(to.top);
    match (standing, moved, sized) {
        (Standing::Elsewhere, _, _) => Err(User32Case::ForegroundOrActiveElsewhere),
        (Standing::Active, false, false) => Ok(HiddenMove::Same),
        (Standing::Active, _, _) => Ok(HiddenMove::Placed { moved, sized, activates: false }),
        (Standing::Unclaimed, true, true) => Ok(HiddenMove::Placed { moved, sized, activates: true }),
        (Standing::Unclaimed, _, _) => Err(User32Case::ActivateHiddenInPlace),
    }
}

/// SetWindowPos(`handle`, HWND_NOTOPMOST, `rect` (左、上、幅、高さ), 0)。
///
/// # 契約
/// - 前: `handle` は呼んだスレッドのウィンドウ @caller
/// - 拒む: [`hidden_move`] の拒む形なら `End`
/// - 後: 移す先を覚えて、このモジュールの頭の順の列を始めて TRUE。最後のエラーは 0 @test(sake::guests swpmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: 番地や長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4]) -> Result<Reply, End>)]
pub(super) fn replace(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, rect: [i32; 4]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let at = ctx.at();
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let desktop = &ctx.dll().desktop;
    let standing = match (desktop.focused, desktop.active) {
        (true, None) => Standing::Unclaimed,
        (true, Some(active)) if active == handle => Standing::Active,
        (true, Some(_)) | (false, _) => Standing::Elsewhere,
    };
    let [left, top, cx, cy] = rect;
    let target = Rect { left, top, right: left.wrapping_add(cx), bottom: top.wrapping_add(cy) };
    let form = hidden_move(window.visible, window.style, window.menu.is_some(), standing, window.window, target).map_err(|case| unsupported(API, case))?;
    ctx.dll_mut().placing.insert(handle, target);
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let pos = |rect, flags| Param::Pos(WindowPos { hwnd: handle, after: OTHER_APP_WINDOW, rect, flags });
    let mut steps = vec![Step::Succeed, send(WM_WINDOWPOSCHANGING, Param::Value(0), pos(rect, 0), Check::Nothing)];
    let (HiddenMove::Placed { sized, activates, .. }, Some(flags)) = (form, form.changed_flags()) else {
        steps.push(Step::Effect(Effect::Unplace(handle)));
        return seq::run(ctx, at.thread, steps, Done::Value(TRUE));
    };
    steps.push(if sized {
        let calc = Param::CalcSize { hwnd: handle, after: OTHER_APP_WINDOW, flags: flags | SWP_NOCLIENTSIZE | SWP_NOCLIENTMOVE };
        send(WM_NCCALCSIZE, Param::Value(1), calc, Check::CalcSize(handle))
    } else {
        Step::Effect(Effect::Shift(handle))
    });
    if activates {
        steps.extend([
            send(WM_WINDOWPOSCHANGING, Param::Value(0), pos([0; 4], SWP_ZORDER), Check::Nothing),
            Step::Effect(Effect::ActivateBehind(handle)),
            send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(OTHER_APP_THREAD), Check::Nothing),
            send(WM_NCACTIVATE, Param::Value(0), Param::Value(0), Check::Nothing),
            send(WM_ACTIVATE, Param::Value(1), Param::Value(0), Check::Nothing),
            Step::FocusIfNone(handle),
        ]);
    }
    steps.push(send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags }, Check::Nothing));
    steps.push(send(WM_UAHINITMENU, Param::Value(0), Param::MenuInit(handle), Check::Equals(INIT_RESULT)));
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

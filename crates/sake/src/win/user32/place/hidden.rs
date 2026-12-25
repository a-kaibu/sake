//! メニューの行のある隠れたポップアップを、HWND_NOTOPMOST と旗 0 の SetWindowPos で動かす (体験版 4025。guest/swpmenu.golden)。
//!
//! 初めに最後のエラーを 0 にして WM_WINDOWPOSCHANGING (渡した値) を送る。旗に SWP_NOACTIVATE が無いので、隠れたままでも、
//! まだ活性でないウィンドウは Z 順の WM_WINDOWPOSCHANGING と活性化 (WM_ACTIVATEAPP・WM_NCACTIVATE・WM_ACTIVATE・フォーカス) を受ける。
//! 大きさが変われば活性化の前に WM_NCCALCSIZE を、長方形が変われば最後に WM_WINDOWPOSCHANGED (既定の処理が WM_MOVE と WM_SIZE を
//! 送る) とメニューの行の WM_UAHINITMENU を送る。活性のウィンドウの長方形が変わらなければ WM_WINDOWPOSCHANGING だけを送る。
//!
//! HWND_TOPMOST は、もう活性の、メニューの行のある枠の無いポップアップの位置と大きさを変える形を同じ列で動かし、WS_EX_TOPMOST を
//! 立てる。Z 順が変わるので SWP_NOZORDER は付かず、終わりの WM_UAHINITMENU は送らない (guest/fullpop.golden の topmost)。

#[cfg(kani)]
mod proofs;

use super::super::family::WS_CHILD;
use super::super::frame::{WS_CAPTION, WS_EX_TOPMOST, WS_POPUP};
use super::super::input::api::OTHER_APP_WINDOW;
use super::super::input::WM_WINDOWPOSCHANGED;
use super::super::seq::{self, Check, Done, Effect, Param, SWP_NOCLIENTMOVE, SWP_NOCLIENTSIZE, Send, Step};
use super::super::{Hwnd, Rect, User};
use super::{HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE, SWP_NOREDRAW, SWP_NOSIZE, SWP_NOZORDER, WM_NCCALCSIZE};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;

/// 旗 0 の SetWindowPos の後ろの窓。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Order {
    /// HWND_NOTOPMOST。
    NoTopmost,
    /// HWND_TOPMOST。
    Topmost,
}

impl Order {
    /// 後ろの窓 `after` の並べ方。
    ///
    /// # 契約
    /// - 拒む: HWND_NOTOPMOST と HWND_TOPMOST の他は `None`
    /// - 後: HWND_NOTOPMOST と HWND_TOPMOST はその並べ方 @kani(user_hidden_order)
    ///
    /// 篩型で絞らない: 後ろの窓はどの値でも (比べるだけ)
    pub(in crate::win::user32) const fn of(after: u32) -> Option<Self> {
        match after {
            HWND_NOTOPMOST => Some(Self::NoTopmost),
            HWND_TOPMOST => Some(Self::Topmost),
            _ => None,
        }
    }
}

/// 動かすウィンドウの活性。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Standing {
    /// もう活性。
    Active {
        /// 活性にしてから初めて Z 順を渡す (IME のウィンドウを自分のすぐ前へ並べ直す。[`crate::win::user32::Local::unsorted`])。
        unsorted: bool,
    },
    /// どのウィンドウも活性でなく、アプリはフォーカスを取れる。
    Unclaimed,
    /// 他のウィンドウが活性か、ホストのウィンドウがフォーカスを持たない。
    Elsewhere,
}

/// 隠れたウィンドウの Z 順の変わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Stacking {
    /// 変わらない (もう活性)。
    Kept,
    /// もう活性で、IME のウィンドウを並べ直す。
    Sorted,
    /// 活性にする。
    Activated,
    /// 最前面にする。
    Topmost,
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
        /// Z 順の変わり方。
        stacking: Stacking,
    },
}

impl HiddenMove {
    /// WM_WINDOWPOSCHANGED の旗: 変わらないものの印に、隠れているので SWP_NOREDRAW、Z 順が変わらなければ SWP_NOZORDER。
    ///
    /// # 契約
    /// - 拒む: 長方形が変わらなければ `None` @kani(user_hidden_move)
    /// - 後: 上の旗 @kani(user_hidden_move) @test(sake::guests swpmenu::the_default_host_matches_windows) @test(sake::guests fullpop::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 真偽の組だけ
    pub(in crate::win::user32) const fn changed_flags(self) -> Option<u32> {
        match self {
            Self::Same => None,
            Self::Placed { moved, sized, stacking } => {
                let still = if moved { 0 } else { SWP_NOMOVE | SWP_NOCLIENTMOVE };
                let kept = if sized { 0 } else { SWP_NOSIZE | SWP_NOCLIENTSIZE };
                let order = match stacking {
                    Stacking::Activated | Stacking::Sorted | Stacking::Topmost => 0,
                    Stacking::Kept => SWP_NOZORDER,
                };
                Some(SWP_NOREDRAW | still | kept | order)
            }
        }
    }
}

/// 長方形 `from` から `to` への、左上と大きさの変わり方。
///
/// # 契約
/// - 後: 左上が違うか、大きさが違うか @kani(user_reveal_shape)
///
/// 篩型で絞らない: 長方形はどの値でも (比べるだけ)
pub(super) const fn changes(from: Rect, to: Rect) -> (bool, bool) {
    let sized = from.right.wrapping_sub(from.left) != to.right.wrapping_sub(to.left) || from.bottom.wrapping_sub(from.top) != to.bottom.wrapping_sub(to.top);
    (from.left != to.left || from.top != to.top, sized)
}

/// 長方形 `from` のウィンドウを `to` へ動かす形。測ったのは、題名の欄とメニューの行 (`menu`) のある隠れた (`visible` が偽)
/// ポップアップを、活性にしながら位置と大きさの両方を変えるか、活性のまま置く形と、題名の欄の無い活性の隠れたポップアップの
/// 位置と大きさの両方を変えて最前面 (`order`) にする形。
///
/// # 契約
/// - 拒む: 見えるウィンドウ、メニューの行の無いか題名の欄の無いかポップアップでないウィンドウ、他のウィンドウが活性のとき、活性にしながら位置か大きさを変えない形、HWND_TOPMOST で上の形でないなら、その場合 @kani(user_hidden_move)
/// - 後: 上の形 @kani(user_hidden_move)
///
/// 篩型で絞らない: 様式と長方形はどの値でも (比べるだけ)
pub(in crate::win::user32) const fn hidden_move(visible: bool, style: u32, menu: bool, standing: Standing, order: Order, from: Rect, to: Rect) -> Result<HiddenMove, User32Case> {
    if visible {
        return Err(User32Case::ReplaceVisible);
    }
    let captioned = style & WS_CAPTION == WS_CAPTION;
    if !menu || style & (WS_POPUP | WS_CHILD) != WS_POPUP || captioned != matches!(order, Order::NoTopmost) {
        return Err(User32Case::ReplaceOtherStyle);
    }
    let (moved, sized) = changes(from, to);
    if matches!(order, Order::Topmost) {
        return if matches!(standing, Standing::Active { .. }) && moved && sized { Ok(HiddenMove::Placed { moved, sized, stacking: Stacking::Topmost }) } else { Err(User32Case::TopmostOtherForm) };
    }
    match (standing, moved, sized) {
        (Standing::Elsewhere, _, _) => Err(User32Case::ForegroundOrActiveElsewhere),
        (Standing::Active { .. }, false, false) => Ok(HiddenMove::Same),
        (Standing::Active { unsorted }, _, _) => Ok(HiddenMove::Placed { moved, sized, stacking: if unsorted { Stacking::Sorted } else { Stacking::Kept } }),
        (Standing::Unclaimed, true, true) => Ok(HiddenMove::Placed { moved, sized, stacking: Stacking::Activated }),
        (Standing::Unclaimed, _, _) => Err(User32Case::ActivateHiddenInPlace),
    }
}

/// SetWindowPos(`handle`, `order` の後ろの窓, `rect` (左、上、幅、高さ), 0)。
///
/// # 契約
/// - 前: `handle` は呼んだスレッドのウィンドウ @caller
/// - 拒む: [`hidden_move`] の拒む形なら `End`
/// - 後: 移す先を覚えて、このモジュールの頭の順の列を始めて TRUE。活性にするなら IME のウィンドウを並べ直す前と覚え、もう活性なら並べ直したことにする ([`crate::win::user32::Local::unsorted`])。HWND_TOPMOST は WS_EX_TOPMOST も立てる。最後のエラーは 0 @test(sake::guests swpmenu::the_default_host_matches_windows) @test(sake::guests swpfirst::the_default_host_matches_windows) @test(sake::guests fullpop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: 番地や長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Order, [i32; 4]) -> Result<Reply, End>)]
pub(super) fn replace(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, order: Order, rect: [i32; 4]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let at = ctx.at();
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let desktop = &ctx.dll().desktop;
    let standing = match (desktop.activation.focused(), desktop.activation.active()) {
        (true, None) => Standing::Unclaimed,
        (true, Some(active)) if active == handle => Standing::Active { unsorted: ctx.dll().local.unsorted == Some(handle) },
        (true, Some(_)) | (false, _) => Standing::Elsewhere,
    };
    let [left, top, cx, cy] = rect;
    let target = Rect { left, top, right: left.wrapping_add(cx), bottom: top.wrapping_add(cy) };
    let form = hidden_move(window.visible(), window.style, window.menu.is_some(), standing, order, window.window, target).map_err(|case| unsupported(API, case))?;
    let ex_style = window.ex_style | WS_EX_TOPMOST;
    ctx.dll_mut().local.unsorted = matches!(standing, Standing::Unclaimed).then_some(handle);
    ctx.dll_mut().placing.insert(handle, target);
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let mut steps = vec![Step::Succeed, super::changing(handle, rect, 0)];
    let (HiddenMove::Placed { sized, stacking, .. }, Some(flags)) = (form, form.changed_flags()) else {
        steps.push(Step::Effect(Effect::Unplace(handle)));
        return seq::run(ctx, at.thread, steps, Done::Value(TRUE));
    };
    steps.push(if sized {
        let calc = Param::CalcSize { hwnd: handle, after: OTHER_APP_WINDOW, flags: flags | SWP_NOCLIENTSIZE | SWP_NOCLIENTMOVE };
        send(WM_NCCALCSIZE, Param::Value(1), calc, Check::CalcSize(handle))
    } else {
        Step::Effect(Effect::Slide(handle))
    });
    match stacking {
        Stacking::Kept | Stacking::Sorted => {}
        Stacking::Activated => steps.extend(super::super::input::activated_steps(handle, super::super::input::Place::Behind, super::super::input::Focused::Settled)),
        Stacking::Topmost => steps.push(Step::Effect(Effect::ExStyle { hwnd: handle, value: ex_style })),
    }
    steps.push(send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags }, Check::Nothing));
    if stacking != Stacking::Topmost {
        steps.push(super::super::menu::init::init_step(handle));
    }
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

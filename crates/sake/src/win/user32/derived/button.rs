//! BUTTON の手続きを受け継いだウィンドウ (体験版 c02c の TNewButton。guest/stdctl.golden)。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::state;
use super::super::api::{WM_CREATE, WM_DESTROY, WM_MOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_SIZE, WM_UAHDESTROYWINDOW};
use super::super::control::{WM_GETDLGCODE, WM_GETFONT, WM_SETFONT};
use super::super::defproc::{NF_QUERY, WM_NOTIFYFORMAT, WM_SETTEXT, WM_SHOWWINDOW, def_window_proc_a};
use super::super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::seq::{self, Check, Done, Param, Send, Step};
use super::super::wintext::{WM_GETTEXT, WM_GETTEXTLENGTH};
use super::super::{Family, Hwnd};
use super::uistate::UIS_INITIALIZE;
use super::{BUTTON_PROC, Creation, Derived, WM_CHANGEUISTATE, WM_QUERYUISTATE, WM_UPDATEUISTATE};

/// 測った作成の様式 (WS_CHILD | WS_CLIPSIBLINGS | WS_TABSTOP | BS_PUSHBUTTON)。
const PUSH_STYLE: u32 = 0x4401_0000;
/// BS_DEFPUSHBUTTON。
const BS_DEFPUSHBUTTON: u32 = 1;
/// DLGC_BUTTON | DLGC_UNDEFPUSHBUTTON。
const PUSH_CODE: u32 = 0x2020;
/// DLGC_BUTTON | DLGC_DEFPUSHBUTTON。
const DEFAULT_CODE: u32 = 0x2010;
/// BM_GETCHECK。
const BM_GETCHECK: u32 = 0x00F0;
/// BM_GETSTATE。
const BM_GETSTATE: u32 = 0x00F2;
/// NFR_ANSI (DefWindowProcA の答え)。
pub(in crate::win::user32) const NFR_ANSI: u32 = 1;

/// 作り方 `creation` のボタンの始めの状態。
///
/// # 契約
/// - 拒む: 測った様式でなければ `None`
/// - 後: フォントの無い、BS_DEFPUSHBUTTON なら既定の、押しボタン @test(sake::guests stdctl::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Creation) -> Option<Derived>)]
pub(super) const fn created(creation: Creation) -> Option<Derived> {
    if creation.style & !BS_DEFPUSHBUTTON != PUSH_STYLE || creation.ex_style != 0 {
        return None;
    }
    Some(Derived::Button { font: 0, default: creation.style & BS_DEFPUSHBUTTON != 0 })
}

/// 押されていないボタンの、状態だけで決まるメッセージの答え (`default` は既定の押しボタンか)。
///
/// # 契約
/// - 拒む: 測っていないメッセージは `None`
/// - 後: WM_GETDLGCODE は 0x2020 (既定なら 0x2010)、BM_GETCHECK・BM_GETSTATE・WM_SIZE・WM_MOVE・WM_SHOWWINDOW・破棄のメッセージは 0 @kani(user_idle_button_answers)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(bool, u32, u32, u32) -> Option<u32>)]
pub(super) const fn answer(default: bool, message: u32, wparam: u32, lparam: u32) -> Option<u32> {
    match (message, wparam, lparam) {
        (WM_GETDLGCODE, 0, 0) => Some(if default { DEFAULT_CODE } else { PUSH_CODE }),
        (WM_SIZE | WM_MOVE | WM_SHOWWINDOW | WM_DESTROY | WM_NCDESTROY | WM_UAHDESTROYWINDOW, _, _) | (BM_GETCHECK | BM_GETSTATE, 0, 0) => Some(0),
        _ => None,
    }
}

/// ボタン `hwnd` のメッセージ (覚えたフォントと、既定の押しボタンか)。
///
/// # 契約
/// - 拒む: 測っていないメッセージなら `End`
/// - 後: [`answer`] の答え。WM_CREATE は、最後のエラーを 0 にし、親へ WM_NOTIFYFORMAT (NF_QUERY) と WM_QUERYUISTATE、自分へ WM_CHANGEUISTATE (UIS_INITIALIZE) を送って 0。WM_SETFONT はフォントを覚えて 0、WM_SETTEXT は文字を替えて TRUE (どちらも最後のエラーは変えない)。他の測ったメッセージは DefWindowProcA と同じ @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, (u32, bool), [u32; 3]) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (font, default): (u32, bool), [message, wparam, lparam]: [u32; 3]) -> Result<Reply, End> {
    if let Some(value) = answer(default, message, wparam, lparam) {
        return Ok(Reply::Return(value));
    }
    match message {
        WM_CREATE => {
            let Some(Family::Child { parent, .. }) = ctx.dll().window(hwnd.0).map(|window| window.family) else {
                return Err(state("子でないボタン"));
            };
            let format = Send { hwnd: parent, message: WM_NOTIFYFORMAT, wparam: Param::Value(hwnd.0), lparam: Param::Value(NF_QUERY), check: Check::Equals(NFR_ANSI) };
            let steps = vec![
                Step::Succeed,
                Step::Send(format),
                Step::Send(Send::values(parent, WM_QUERYUISTATE, 0, 0)),
                Step::Send(Send::values(hwnd, WM_CHANGEUISTATE, UIS_INITIALIZE, 0)),
            ];
            let thread = ctx.thread();
            seq::run(ctx, thread, steps, Done::Value(0))
        }
        WM_GETFONT => Ok(Reply::Return(font)),
        WM_SETFONT => {
            super::remember_font(ctx, hwnd, wparam)?;
            Ok(Reply::Return(0))
        }
        WM_SETTEXT => super::set_text(ctx, BUTTON_PROC, hwnd, lparam, None),
        WM_NCCALCSIZE | WM_GETTEXT | WM_GETTEXTLENGTH | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_CHANGEUISTATE | WM_UPDATEUISTATE => {
            def_window_proc_a(ctx, (hwnd.0, message, wparam, lparam))
        }
        _ => Err(unsupported(BUTTON_PROC, User32Case::UnmeasuredDerivedMessage)),
    }
}

#[cfg(kani)]
mod proofs {
    use super::answer;

    #[kani::proof]
    #[kani::unwind(1)]
    fn user_idle_button_answers() {
        let (default, message, wparam, lparam): (bool, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
        if let Some(value) = answer(default, message, wparam, lparam) {
            assert_eq!(value, if message != 0x0087 { 0 } else if default { 0x2010 } else { 0x2020 });
        }
    }
}

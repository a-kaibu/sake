//! LISTBOX の手続きを受け継いだウィンドウ (体験版 c02c の TNewCheckListBox。guest/stdctl.golden)。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use super::super::api::{WM_CREATE, WM_DESTROY, WM_MOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_SIZE, WM_UAHDESTROYWINDOW};
use super::super::control::{WM_GETDLGCODE, WM_GETFONT, WM_SETFONT};
use super::super::defproc::def_window_proc_a;
use super::super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::seq::{self, Done};
use super::super::wintext::{WM_GETTEXT, WM_GETTEXTLENGTH};
use super::super::Hwnd;
use super::{Creation, Derived, LIST_BOX_PROC, WM_UPDATEUISTATE};

/// 測った作成の様式 (WS_CHILD | WS_CLIPSIBLINGS | WS_VSCROLL | WS_HSCROLL | WS_TABSTOP | LBS_NOINTEGRALHEIGHT | LBS_HASSTRINGS |
/// LBS_OWNERDRAWVARIABLE | LBS_NOTIFY)。
const MEASURED_STYLE: u32 = 0x4431_0161;
/// WS_EX_CLIENTEDGE。
const MEASURED_EX_STYLE: u32 = 0x0000_0200;
/// WS_VSCROLL。
const WS_VSCROLL: u32 = 0x0020_0000;
/// WS_HSCROLL。
const WS_HSCROLL: u32 = 0x0010_0000;
/// DLGC_WANTARROWS | DLGC_WANTCHARS。
const DIALOG_CODE: u32 = 0x0081;
/// 項目の無い一覧の、項目の高さ (システムのフォントの高さ)。
const ITEM_HEIGHT: u32 = 16;
/// LB_RESETCONTENT。
const LB_RESETCONTENT: u32 = 0x0184;
/// LB_GETCOUNT。
const LB_GETCOUNT: u32 = 0x018B;
/// LB_GETTOPINDEX。
const LB_GETTOPINDEX: u32 = 0x018E;
/// LB_SETTOPINDEX。
const LB_SETTOPINDEX: u32 = 0x0197;
/// LB_GETITEMHEIGHT。
const LB_GETITEMHEIGHT: u32 = 0x01A1;

/// 作り方 `creation` の一覧の始めの状態。
///
/// # 契約
/// - 拒む: 測った様式でなければ `None`
/// - 後: フォントの無い一覧 @test(sake::guests stdctl::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Creation) -> Option<Derived>)]
pub(super) const fn created(creation: Creation) -> Option<Derived> {
    if creation.style == MEASURED_STYLE && creation.ex_style == MEASURED_EX_STYLE { Some(Derived::ListBox { font: 0 }) } else { None }
}

/// 項目の無い一覧の WM_SIZE が外す棒: 縦があれば縦、無くて横があれば横。
///
/// # 契約
/// - 拒む: 棒の無い様式は `None`
/// - 後: 棒を一つ外した様式 @kani(user_empty_list_bars)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを下ろすだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> Option<u32>)]
pub(super) const fn without_bar(style: u32) -> Option<u32> {
    if style & WS_VSCROLL != 0 {
        Some(style & !WS_VSCROLL)
    } else if style & WS_HSCROLL != 0 {
        Some(style & !WS_HSCROLL)
    } else {
        None
    }
}

/// 項目の無い一覧の、状態だけで決まるメッセージの答え。
///
/// # 契約
/// - 拒む: 測っていないメッセージは `None`
/// - 後: 数・始めの位置・一覧を空にする答えは 0、項目 0 の高さは 16、WM_GETDLGCODE は 0x81、WM_CREATE は 1、WM_MOVE と破棄のメッセージは 0 @kani(user_empty_list_answers)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32, u32) -> Option<u32>)]
pub(super) const fn answer(message: u32, wparam: u32, lparam: u32) -> Option<u32> {
    match (message, wparam, lparam) {
        (WM_CREATE, _, _) => Some(1),
        (WM_MOVE | WM_DESTROY | WM_NCDESTROY | WM_UAHDESTROYWINDOW, _, _) | (LB_GETCOUNT | LB_GETTOPINDEX | LB_SETTOPINDEX | LB_RESETCONTENT, 0, 0) => Some(0),
        (LB_GETITEMHEIGHT, 0, 0) => Some(ITEM_HEIGHT),
        (WM_GETDLGCODE, 0, 0) => Some(DIALOG_CODE),
        _ => None,
    }
}

/// 一覧 `hwnd` のメッセージ (覚えたフォントは `font`)。
///
/// # 契約
/// - 拒む: 測っていないメッセージなら `End`
/// - 後: [`answer`] の答え。WM_SIZE は、項目が無いので要らない棒を一つ外し ([`without_bar`])、枠を変える列の中の WM_SIZE が残りを外す。WM_NCCALCSIZE は既定の処理の後で、WM_SETFONT はフォントを覚えた後で、最後のエラーを 0 にする。他の測ったメッセージは DefWindowProcA と同じ @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — フォントを覚えた後か、列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, [u32; 3]) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32, [message, wparam, lparam]: [u32; 3]) -> Result<Reply, End> {
    if let Some(value) = answer(message, wparam, lparam) {
        return Ok(Reply::Return(value));
    }
    match message {
        WM_NCCALCSIZE => {
            if wparam == 0 {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            def_window_proc_a(ctx, (hwnd.0, message, wparam, lparam))
        }
        WM_SIZE => {
            let style = ctx.dll().window(hwnd.0).map_or(0, |window| window.style);
            let Some(style) = without_bar(style) else { return Ok(Reply::Return(0)) };
            let steps = super::edges::restyle_steps(ctx, hwnd, style)?;
            let thread = ctx.thread();
            seq::run(ctx, thread, steps, Done::Value(0))
        }
        WM_GETFONT => Ok(Reply::Return(font)),
        WM_SETFONT => {
            super::remember_font(ctx, hwnd, wparam)?;
            ctx.fail(WinError::SUCCESS, 0)
        }
        WM_GETTEXT | WM_GETTEXTLENGTH | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_UPDATEUISTATE => def_window_proc_a(ctx, (hwnd.0, message, wparam, lparam)),
        _ => Err(unsupported(LIST_BOX_PROC, User32Case::UnmeasuredDerivedMessage)),
    }
}

#[cfg(kani)]
mod proofs {
    use super::{answer, without_bar};

    #[kani::proof]
    #[kani::unwind(1)]
    fn user_empty_list_bars() {
        let style: u32 = kani::any();
        match without_bar(style) {
            Some(less) => assert!(less == style & !0x0020_0000 && style & 0x0020_0000 != 0 || less == style & !0x0010_0000 && style & 0x0030_0000 == 0x0010_0000),
            None => assert_eq!(style & 0x0030_0000, 0),
        }
    }

    #[kani::proof]
    #[kani::unwind(1)]
    fn user_empty_list_answers() {
        let (message, wparam, lparam): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
        if let Some(value) = answer(message, wparam, lparam) {
            assert_eq!(value, match message { 0x0001 => 1, 0x01A1 => 16, 0x0087 => 0x81, _ => 0 });
            assert!(message < 0x0091 || wparam == 0 && lparam == 0);
        }
    }
}

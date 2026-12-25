//! STATIC の手続きを受け継いだウィンドウ (体験版 c02c の TNewStaticText。guest/stdctl.golden)。

use crate::end::End;
use crate::win::args::{Lparam, MessageNumber, Wparam};
use crate::win::Reply;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use super::super::api::{WM_CREATE, WM_DESTROY, WM_MOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_SIZE, WM_UAHDESTROYWINDOW};
use super::super::control::{WM_GETDLGCODE, WM_GETFONT, WM_SETFONT};
use super::super::defproc::{WM_ERASEBKGND, WM_NCPAINT, WM_SETTEXT, WM_SHOWWINDOW, def_window_proc_a};
use super::super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::retrieve::{HTCLIENT, WM_NCHITTEST, WM_PAINT};
use super::super::wintext::{WM_GETTEXT, WM_GETTEXTLENGTH};
use super::super::Hwnd;
use super::{Creation, Derived, STATIC_PROC, WM_UPDATEUISTATE};

/// 測った作成の様式 (WS_CHILD | WS_CLIPSIBLINGS | SS_NOTIFY | SS_NOPREFIX) の、文字の置き方の他。
const MEASURED_STYLE: u32 = 0x4400_0180;
/// SS_TYPEMASK: 文字の置き方。0 (SS_LEFT) は折り返す。
const TYPE: u32 = 0x1F;
/// SS_LEFTNOWORDWRAP: 折り返さない。
const NO_WRAP: u32 = 0x0C;
/// DLGC_STATIC。
const DIALOG_CODE: u32 = 0x0100;

/// 作り方 `creation` の文字の始めの状態。
///
/// # 契約
/// - 拒む: 測った様式でなければ `None`
/// - 後: フォントの無い文字 @test(sake::guests stdctl::the_default_host_matches_windows) @kani(user_label_styles)
///
/// 篩型で絞らない: 様式はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Creation) -> Option<Derived>)]
pub(super) const fn created(creation: Creation) -> Option<Derived> {
    if (creation.style == MEASURED_STYLE || creation.style == MEASURED_STYLE | NO_WRAP) && creation.ex_style == 0 { Some(Derived::Static { font: 0 }) } else { None }
}

/// 様式 `style` の文字を折り返すか。
///
/// # 契約
/// - 後: SS_LEFTNOWORDWRAP でなければ真 (作れるのは SS_LEFT と SS_LEFTNOWORDWRAP だけ) @kani(user_label_styles)
///
/// 篩型で絞らない: 様式はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn wraps(style: u32) -> bool {
    style & TYPE != NO_WRAP
}

/// 文字の、状態に依らないメッセージの答え。
///
/// # 契約
/// - 拒む: 測っていないメッセージは `None`
/// - 後: WM_GETDLGCODE は 0x100、WM_NCHITTEST は HTCLIENT (SS_NOTIFY があるので。guest/frompoint.golden)、WM_SIZE・WM_MOVE・WM_SHOWWINDOW・破棄のメッセージは 0 @kani(user_label_answers)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32, u32) -> Option<u32>)]
pub(super) const fn answer(message: u32, wparam: u32, lparam: u32) -> Option<u32> {
    match (message, wparam, lparam) {
        (WM_GETDLGCODE, 0, 0) => Some(DIALOG_CODE),
        (WM_NCHITTEST, 0, _) => Some(HTCLIENT),
        (WM_SIZE | WM_MOVE | WM_SHOWWINDOW | WM_DESTROY | WM_NCDESTROY | WM_UAHDESTROYWINDOW, _, _) => Some(0),
        _ => None,
    }
}

/// 文字 `hwnd` のメッセージ (覚えたフォントは `font`)。
///
/// # 契約
/// - 拒む: 測っていないメッセージなら `End`
/// - 後: [`answer`] の答え。WM_CREATE は最後のエラーを 0 にして 0、WM_SETFONT はフォントを覚えて 0、WM_SETTEXT は文字を替えて (見えていれば [`super::paint::rewritten`] でその場で描いて) TRUE、WM_PAINT は [`super::paint::label`]、WM_ERASEBKGND は何もせず TRUE。他の測ったメッセージは DefWindowProcA と同じ @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::wizard wizpaint_matches_japanese_windows) @test(sake::wizard wiznext_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, [u32; 3]) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32, [message, wparam, lparam]: [u32; 3]) -> Result<Reply, End> {
    if let Some(value) = answer(message, wparam, lparam) {
        return Ok(Reply::Return(value));
    }
    match message {
        WM_CREATE => ctx.fail(WinError::SUCCESS, 0),
        WM_GETFONT => Ok(Reply::Return(font)),
        WM_SETFONT => {
            super::remember_font(ctx, hwnd, wparam)?;
            Ok(Reply::Return(0))
        }
        WM_SETTEXT => {
            let done = super::set_text(ctx, STATIC_PROC, hwnd, lparam, None)?;
            if matches!(done, Reply::Return(TRUE)) && super::super::family::shown(ctx.dll(), hwnd) { super::paint::rewritten(ctx, hwnd, font) } else { Ok(done) }
        }
        WM_PAINT => super::paint::label(ctx, hwnd, font),
        WM_ERASEBKGND => Ok(Reply::Return(TRUE)),
        WM_NCCALCSIZE | WM_NCPAINT | WM_GETTEXT | WM_GETTEXTLENGTH | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_UPDATEUISTATE => def_window_proc_a(ctx, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam))),
        _ => Err(unsupported(STATIC_PROC, User32Case::UnmeasuredDerivedMessage)),
    }
}

#[cfg(kani)]
mod proofs;

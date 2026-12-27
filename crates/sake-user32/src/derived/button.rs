//! BUTTON の手続きを受け継いだウィンドウ (体験版 c02c の TNewButton。guest/stdctl.golden)。

use crate::seq::Words;
use sake::end::End;
use sake::win::args::{Lparam, MessageNumber, Wparam};
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::state;
use super::super::api::{WM_CREATE, WM_DESTROY, WM_MOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_SIZE, WM_UAHDESTROYWINDOW};
use super::super::control::{WM_GETDLGCODE, WM_GETFONT, WM_SETFONT};
use super::super::caption::GWL_STYLE;
use super::super::defproc::{NF_QUERY, WM_ERASEBKGND, WM_NCPAINT, WM_NOTIFYFORMAT, WM_SETTEXT, WM_SHOWWINDOW, WM_STYLECHANGED, WM_STYLECHANGING, def_window_proc_a};
use super::super::input::{WM_KEYUP, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::retrieve::{HTCLIENT, WM_NCHITTEST, WM_PAINT};
use super::super::defproc::NFR_ANSI;
use super::super::seq::{self, Check, Done, Effect, Param, Send, Step, WM_IME_SETCONTEXT, WM_KILLFOCUS, WM_SETFOCUS};
use super::super::wintext::{WM_GETTEXT, WM_GETTEXTLENGTH};
use super::super::{Family, Hwnd, family};
use super::uistate::{SHOW_ALL, UIS_INITIALIZE};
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
/// BM_SETSTYLE。
const BM_SETSTYLE: u32 = 0x00F4;
/// VK_TAB。
const VK_TAB: u32 = 0x09;
/// VK_RETURN。
const VK_RETURN: u32 = 0x0D;

/// 作り方 `creation` のボタンの始めの状態。
///
/// # 契約
/// - 拒む: 測った様式でなければ `None`
/// - 後: フォントの無い押しボタン @test(sake::guests stdctl::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Creation) -> Option<Derived>)]
pub(super) const fn created(creation: Creation) -> Option<Derived> {
    if creation.style & !BS_DEFPUSHBUTTON != PUSH_STYLE || creation.ex_style != 0 {
        return None;
    }
    Some(Derived::Button { font: 0 })
}

/// 押されていないボタンの、状態だけで決まるメッセージの答え (`default` は既定の押しボタンか)。
///
/// # 契約
/// - 拒む: 測っていないメッセージは `None`
/// - 後: WM_GETDLGCODE は 0x2020 (既定なら 0x2010)、WM_NCHITTEST は HTCLIENT (guest/frompoint.golden)、BM_GETCHECK・BM_GETSTATE・Enter の WM_KEYUP (guest/wiznext.ja-golden)・Tab の WM_KEYUP (guest/wizrich.ja-golden)・様式 (GWL_STYLE) の WM_STYLECHANGED (guest/wizrich.ja-golden)・WM_SIZE・WM_MOVE・WM_SHOWWINDOW・破棄のメッセージは 0 @kani(user_idle_button_answers)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(bool, u32, u32, u32) -> Option<u32>)]
pub(super) const fn answer(default: bool, message: u32, wparam: u32, lparam: u32) -> Option<u32> {
    match (message, wparam, lparam) {
        (WM_GETDLGCODE, 0, 0) => Some(if default { DEFAULT_CODE } else { PUSH_CODE }),
        (WM_NCHITTEST, 0, _) => Some(HTCLIENT),
        (WM_SIZE | WM_MOVE | WM_SHOWWINDOW | WM_DESTROY | WM_NCDESTROY | WM_UAHDESTROYWINDOW, _, _) | (BM_GETCHECK | BM_GETSTATE, 0, 0) | (WM_KEYUP, VK_RETURN | VK_TAB, _) | (WM_STYLECHANGED, GWL_STYLE, _) => Some(0),
        _ => None,
    }
}

/// 様式 `style` のボタンが既定の押しボタンか。
///
/// # 契約
/// - 後: BS_DEFPUSHBUTTON があれば真 @kani(user_button_restyled)
///
/// 篩型で絞らない: 様式はどのビットでも (ビットを見るだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn default(style: u32) -> bool {
    style & BS_DEFPUSHBUTTON != 0
}

/// 様式 `style` のボタンの、BM_SETSTYLE の後の様式。
///
/// # 契約
/// - 拒む: BS_PUSHBUTTON と BS_DEFPUSHBUTTON の間の変化で、描き直しを求めるもの (guest/wizrich.ja-golden) でなければ `None`
/// - 後: 下の語だけを替えた様式 @kani(user_button_restyled)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32, u32) -> Option<u32>)]
const fn restyled(style: u32, wparam: u32, lparam: u32) -> Option<u32> {
    if lparam == 1 && wparam <= BS_DEFPUSHBUTTON && style & 0xFFFF == wparam ^ BS_DEFPUSHBUTTON { Some(style ^ BS_DEFPUSHBUTTON) } else { None }
}

/// 子 `hwnd` の親が見えているか (子が自分で隠れていても)。
///
/// # 契約
/// - 後: 親とその上が全て見えていれば真 @test(sake::wizard wizrun_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> bool)]
fn seated(user: &User, hwnd: Hwnd) -> bool {
    matches!(user.window(hwnd.0).map(|window| window.family), Some(Family::Child { parent, .. }) if family::shown(user, parent))
}

/// ボタン `hwnd` の BM_SETSTYLE。
///
/// # 契約
/// - 拒む: 見えるフォームの中にないボタンと、[`restyled`] の拒むものなら `End`
/// - 後: WM_STYLECHANGING を送り、様式を替え、最後のエラーを ERROR_INVALID_HANDLE にし、WM_STYLECHANGED を送って 0。見えていれば、消去を求めて全体を描き直させる @test(sake::wizard wizrich_matches_japanese_windows) @test(sake::wizard wizrun_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
fn restyle(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, wparam: u32, lparam: u32) -> Result<Reply, End> {
    let old = ctx.dll().window(hwnd.0).ok_or(state("様式を替えるボタンが無い"))?.style;
    let new = restyled(old, wparam, lparam).filter(|_| seated(ctx.dll(), hwnd)).ok_or(unsupported(BUTTON_PROC, User32Case::UnmeasuredDerivedMessage))?;
    let send = |message| Step::Send(Send { hwnd, message, wparam: Param::Value(GWL_STYLE), lparam: Param::Style([old, new]), check: Check::Nothing });
    let mut steps = vec![
        send(WM_STYLECHANGING),
        Step::Effect(Effect::Style { hwnd, value: new }),
        Step::Error(WinError::INVALID_HANDLE),
        send(WM_STYLECHANGED),
    ];
    if family::shown(ctx.dll(), hwnd) {
        steps.push(Step::Effect(Effect::Invalidate(hwnd)));
    }
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// ボタン `hwnd` のメッセージ (`font` は覚えたフォント)。
///
/// # 契約
/// - 拒む: 測っていないメッセージなら `End`
/// - 後: [`answer`] の答え。WM_CREATE は、最後のエラーを 0 にし、親へ WM_NOTIFYFORMAT (NF_QUERY) と WM_QUERYUISTATE、自分へ WM_CHANGEUISTATE (UIS_INITIALIZE) を送って 0。WM_SETFONT はフォントを覚えて 0、WM_SETTEXT は文字を替えて TRUE (どちらも最後のエラーは変えない。隠れていても親の見えるボタンの WM_SETTEXT は 0 にする)。見えるボタンの WM_SETTEXT は [`super::paint::renamed`] でその場で描く。WM_PAINT は [`super::paint::button`]、BM_SETSTYLE は [`restyle`]、WM_ERASEBKGND は何もせず TRUE、WM_SETFOCUS・WM_KILLFOCUS は全体を描き直させて 0 (WM_KILLFOCUS は最後のエラーも 0 にする)。見えるボタンの、点線と下線を現す WM_UPDATEUISTATE は [`super::paint::cued`] でその場で描く。他の測ったメッセージは DefWindowProcA と同じ @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::wizard wizpaint_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, [u32; 3]) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32, [message, wparam, lparam]: [u32; 3]) -> Result<Reply, End> {
    let style = ctx.dll().window(hwnd.0).ok_or(state("メッセージを受けるボタンが無い"))?.style;
    if let Some(value) = answer(default(style), message, wparam, lparam) {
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
                Step::Send(Send::values(parent, Words { message: WM_QUERYUISTATE, wparam: 0, lparam: 0 })),
                Step::Send(Send::values(hwnd, Words { message: WM_CHANGEUISTATE, wparam: UIS_INITIALIZE, lparam: 0 })),
            ];
            let thread = ctx.thread();
            seq::run(ctx, thread, steps, Done::Value(0))
        }
        WM_GETFONT => Ok(Reply::Return(font)),
        WM_SETFONT => {
            super::remember_font(ctx, hwnd, wparam)?;
            Ok(Reply::Return(0))
        }
        WM_SETTEXT if family::shown(ctx.dll(), hwnd) => {
            let reply = super::set_text(ctx, BUTTON_PROC, hwnd, lparam, None)?;
            if matches!(reply, Reply::Return(TRUE)) { super::paint::renamed(ctx, hwnd) } else { Ok(reply) }
        }
        WM_SETTEXT => {
            let error = seated(ctx.dll(), hwnd).then_some(WinError::SUCCESS);
            super::set_text(ctx, BUTTON_PROC, hwnd, lparam, error)
        }
        WM_PAINT => super::paint::button(ctx, hwnd),
        WM_ERASEBKGND => Ok(Reply::Return(TRUE)),
        BM_SETSTYLE => restyle(ctx, hwnd, wparam, lparam),
        WM_SETFOCUS => {
            super::paint::focus_moved(ctx, hwnd)?;
            Ok(Reply::Return(0))
        }
        WM_KILLFOCUS => {
            super::paint::focus_moved(ctx, hwnd)?;
            ctx.fail(WinError::SUCCESS, 0)
        }
        WM_UPDATEUISTATE if [wparam, lparam] == [SHOW_ALL, 0] && family::shown(ctx.dll(), hwnd) => super::paint::cued(ctx, hwnd),
        WM_NCCALCSIZE | WM_NCPAINT | WM_STYLECHANGING | WM_IME_SETCONTEXT | WM_GETTEXT | WM_GETTEXTLENGTH | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_CHANGEUISTATE | WM_UPDATEUISTATE | WM_QUERYUISTATE => {
            def_window_proc_a(ctx, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam)))
        }
        _ => Err(unsupported(BUTTON_PROC, User32Case::UnmeasuredDerivedMessage)),
    }
}

#[cfg(kani)]
mod proofs;

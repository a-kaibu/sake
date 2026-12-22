//! 題名の欄のアイコンを尋ねる印と、それを使う様式の変化 (shell32 の DragAcceptFiles と WM_STYLECHANGED の既定の処理)。
//!
//! Windows 実機 guest/dragaccept.golden: ウィンドウごとに WM_GETICON (ICON_SMALL2・ICON_SMALL・ICON_BIG) を一度だけ送る。
//! 枠の変化 (DrawMenuBar)・WM_NCACTIVATE の既定の処理・WM_STYLECHANGED の既定の処理のうち最初のものが送り、後のものは
//! 送らない。最後のエラーを 0 にするのはプロセスで最初の一度だけ。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::Reply;

use super::defproc::{ICON_BIG, ICON_SMALL, ICON_SMALL2, WM_GETICON};
use super::seq::{self, Check, Done, Effect, Param, Send, Step};
use super::{Hwnd, User};

/// WM_STYLECHANGING・WM_STYLECHANGED。
const WM_STYLECHANGING: u32 = 0x007C;
const WM_STYLECHANGED: u32 = 0x007D;
/// GWL_EXSTYLE (WM_STYLECHANGED の wParam)。
pub(super) const GWL_EXSTYLE: u32 = (-20i32).cast_unsigned();
/// GWL_STYLE (WM_STYLECHANGED の wParam)。
pub(super) const GWL_STYLE: u32 = (-16i32).cast_unsigned();
/// WS_EX_ACCEPTFILES。
pub(super) const WS_EX_ACCEPTFILES: u32 = 0x0000_0010;

/// 題名の欄にアイコンを描く様式か。システムメニューの無い題名の欄はアイコンの場所が無く、Windows は尋ねない
/// (Windows 実機 guest/hidfocus.golden)。
///
/// # 契約
/// - 後: WS_CAPTION の二つのビットと WS_SYSMENU が共に立っていれば真 @kani(user_shows_icon) @test(sake::guests hidfocus::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn shows_icon(style: u32) -> bool {
    super::frame::captioned(style) && style & super::frame::WS_SYSMENU != 0
}

/// ウィンドウ `handle` の題名の欄を用意する段を作り、印を付ける: 題名の欄のあるウィンドウがプロセスで最初なら最後のエラーを
/// 0 にし、アイコンの場所 ([`shows_icon`]) があってまだ尋ねていないウィンドウなら WM_GETICON を ICON_SMALL2・ICON_SMALL・
/// ICON_BIG の順に送る。どちらでもなければ空。
///
/// # 契約
/// - 拒む: なし
/// - 後: 上の段 @test(sake::guests oncecapmove::the_default_host_matches_windows) @test(sake::guests dragaccept::the_default_host_matches_windows) @test(sake::guests ncactcap::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (印を付けるだけ)
#[flux_rs::spec(fn(&mut User, Hwnd) -> Vec<Step>)]
pub(super) fn ask_icons(user: &mut User, handle: Hwnd) -> Vec<Step> {
    let asked = ask_icons_once(user, handle);
    let mut steps = if asked.first_in_process { vec![Step::Succeed] } else { Vec::new() };
    if asked.first_in_window {
        steps.extend(icon_steps(handle));
    }
    steps
}

/// 題名の欄の用意が初めてか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct IconsAsked {
    /// 題名の欄の用意がプロセスで初めて (最後のエラーが 0 になる)。
    pub first_in_process: bool,
    /// アイコンの場所のあるウィンドウで初めて (WM_GETICON を送る)。
    pub first_in_window: bool,
}

/// ウィンドウ `handle` の題名の欄の用意が初めてかを答えて、印を付ける。
///
/// # 契約
/// - 後: 付ける前に印が無かったか。題名の欄の無いウィンドウと無いウィンドウは何も変えずにどちらも偽 (guest/ownedpop.golden の pos.top、guest/oncecapframe.golden の bare)。システムメニューの無いものはプロセスの印だけを付けて `first_in_window` は偽 (guest/oncecapframe.golden の first) @test(sake::guests menuicon::the_default_host_matches_windows) @test(sake::guests oncecapframe::the_default_host_matches_windows)
/// - 変える: user
///
/// 篩型で絞らない: ハンドルはどの値でも (印を付けるだけ)
#[flux_rs::spec(fn(&mut User, Hwnd) -> IconsAsked)]
pub(super) fn ask_icons_once(user: &mut User, handle: Hwnd) -> IconsAsked {
    let Some(window) = user.windows.get_mut(&handle).filter(|window| super::frame::captioned(window.style)) else {
        return IconsAsked::default();
    };
    let first_in_window = shows_icon(window.style) && !core::mem::replace(&mut window.caption_icons_asked, true);
    IconsAsked { first_in_process: !core::mem::replace(&mut user.local.caption_icons_loaded, true), first_in_window }
}

/// 題名の欄のアイコンを尋ねる WM_GETICON の段。
///
/// # 契約
/// - 後: `handle` への WM_GETICON を ICON_SMALL2・ICON_SMALL・ICON_BIG の順に送る段 @test(sake::guests dragaccept::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd) -> [Step; 3])]
pub(super) fn icon_steps(handle: Hwnd) -> [Step; 3] {
    [ICON_SMALL2, ICON_SMALL, ICON_BIG].map(|kind| Step::Send(Send::values(handle, WM_GETICON, kind, 0)))
}

/// WM_STYLECHANGED の既定の処理が題名の欄を用意するか ([`ask_icons`]): 題名の欄があってメニューの
/// 無いウィンドウが、値が変わらなくても、まだ尋ねていなければ用意する (guest/ownedform.golden の exstyle・dragaccept.golden の
/// on)。題名の欄の無いウィンドウは何もしない (guest/oncecapstyle.golden の bare)。様式 (GWL_STYLE) も同じ
/// (guest/dxutwin.golden の restyle)。
///
/// # 契約
/// - 拒む: 様式 (GWL_STYLE など) が変わるか、メニューのあるウィンドウの拡張様式が変わるか、メニューと題名の欄のあるウィンドウがまだ尋ねていない (Windows で測っていない) ならその場合
/// - 後: 上の答え @test(sake::guests ownedform::the_default_host_matches_windows) @test(sake::guests oncecapstyle::the_default_host_matches_windows) @kani(user_style_change_asks)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32, [u32; 2], bool, bool, bool) -> Result<bool, User32Case>)]
pub(super) const fn style_change_asks(index: u32, [old, new]: [u32; 2], captioned: bool, menu: bool, asked: bool) -> Result<bool, User32Case> {
    let same = old == new;
    if index != GWL_EXSTYLE && index != GWL_STYLE {
        return if same { Ok(false) } else { Err(User32Case::StyleChangedOtherIndex) };
    }
    if menu {
        return if same && (asked || !captioned) { Ok(false) } else { Err(User32Case::StyleChangedOtherWindow) };
    }
    if !captioned && !same && index == GWL_STYLE {
        return Err(User32Case::StyleChangedOtherWindow);
    }
    Ok(captioned && !asked)
}

/// WM_STYLECHANGED の既定の処理: `lparam` の STYLESTRUCT を読み、[`style_change_asks`] が尋ねるなら [`ask_icons`] の段を
/// 送って 0、他は何も送らずに 0。
///
/// # 契約
/// - 拒む: [`style_change_asks`] の拒む形なら `End`
/// - 後: 上の答え。STYLESTRUCT を読めなければアクセス違反 @test(sake::guests dragaccept::the_default_host_matches_windows) @test(the_sdlwindow_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 尋ねた印を付けた後で列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn style_changed(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, wparam: u32, lparam: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let styles = match ctx.read_or_raise::<[u32; 2]>(Va::new(lparam))? {
        Ok(styles) => styles,
        Err(reply) => return Ok(reply),
    };
    let Some((style, menu, asked)) = ctx.dll().window(handle.0).map(|window| (window.style, window.menu.is_some(), window.caption_icons_asked)) else {
        return Ok(Reply::Return(0));
    };
    let captioned = super::frame::captioned(style);
    match style_change_asks(wparam, styles, captioned, menu, asked) {
        Ok(true) => {
            let steps = ask_icons(ctx.dll_mut(), handle);
            seq::run(ctx, at.thread, steps, Done::Value(0))
        }
        Ok(false) => Ok(Reply::Return(0)),
        Err(case) => Err(crate::win::api::unsupported("DefWindowProcA", case)),
    }
}

/// DragAcceptFiles の拡張様式: `accept` なら WS_EX_ACCEPTFILES を立て、違えば下ろす。
///
/// # 契約
/// - 拒む: なし
/// - 後: 他のビットはそのままで WS_EX_ACCEPTFILES だけを `accept` にした様式 @kani(user_accept_files_style)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 様式はどのビットでも (1 ビットを替えるだけ)
#[flux_rs::spec(fn(u32, bool) -> u32)]
pub(super) const fn accept_files_style(old: u32, accept: bool) -> u32 {
    if accept { old | WS_EX_ACCEPTFILES } else { old & !WS_EX_ACCEPTFILES }
}

/// DragAcceptFiles の user32 の側: 様式が変わらなくても WM_STYLECHANGING (GWL_EXSTYLE、前と後の拡張様式) を送り、
/// 拡張様式を替え、WM_STYLECHANGED を送る (Windows 実機 guest/dragaccept.golden)。
///
/// # 契約
/// - 拒む: 列を始められなければ `End`
/// - 後: ウィンドウが無ければ `None`。他は上の列を始める答え (返る値は 0) @test(sake::guests dragaccept::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ウィンドウを探すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, bool) -> Result<Option<Reply>, End>)]
pub(in crate::win) fn accept_files(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, accept: bool) -> Result<Option<Reply>, End> {
    let at = ctx.at();
    let Some(old) = ctx.dll().window(hwnd).map(|window| window.ex_style) else {
        return Ok(None);
    };
    let handle = Hwnd(hwnd);
    let new = accept_files_style(old, accept);
    let send = |message| Step::Send(Send { hwnd: handle, message, wparam: Param::Value(GWL_EXSTYLE), lparam: Param::Style([old, new]), check: Check::Nothing });
    let steps = vec![send(WM_STYLECHANGING), Step::Effect(Effect::ExStyle { hwnd: handle, value: new }), send(WM_STYLECHANGED)];
    seq::run(ctx, at.thread, steps, Done::Value(0)).map(Some)
}

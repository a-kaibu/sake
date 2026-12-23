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

use super::defproc::{ICON_BIG, ICON_SMALL, ICON_SMALL2, WM_GETICON, WM_STYLECHANGED, WM_STYLECHANGING};
use super::seq::{self, Check, Done, Effect, Param, Send, Step};
use super::{Hwnd, User};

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

/// 題名の欄が画面に出ているか。
///
/// # 契約
/// - 後: 見えていて題名の枠 (WS_CAPTION の両方のビット) があれば真 @test(sake::guests sdlwindow::the_default_host_matches_windows) @test(sake::guests iconvis::the_default_host_matches_windows)
#[must_use]
pub(super) const fn shown(window: &super::Window) -> bool {
    window.visible && super::frame::captioned(window.style)
}

/// ウィンドウ `handle` の題名の欄を用意する段 ([`Step::AskIcons`] の中身) を作り、印を付ける: 題名の欄のあるウィンドウがプロセスで
/// 最初なら最後のエラーを 0 にし、アイコンの場所 ([`shows_icon`]) があってまだ尋ねていないウィンドウなら WM_GETICON を ICON_SMALL2・
/// ICON_SMALL・ICON_BIG の順に、アイコンを答えるまで送る。どちらでもなければ空。段に着いた時に決めるので、列の途中の手続きが先に
/// 尋ねさせていれば尋ねない (Windows 実機 guest/qlieform.golden: SetMenu の送る WM_SIZE の中の SetScrollInfo)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 上の段 @test(sake::guests oncecapmove::the_default_host_matches_windows) @test(sake::guests dragaccept::the_default_host_matches_windows) @test(sake::guests ownedpop::the_default_host_matches_windows) @test(sake::guests qlieform::the_default_host_matches_windows) @test(sake::guests ncactcap::the_default_host_matches_windows)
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

/// プロセスで最初に枠を変えるか題名の欄のアイコンを尋ねる段 ([`Step::LoadIcons`] の中身): 最後のエラーを 0 にする。
///
/// # 契約
/// - 拒む: なし
/// - 後: プロセスで最初なら最後のエラーを 0 にする段で、印を付ける。他は空 @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests menuicon::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut User) -> Vec<Step>)]
pub(super) fn load_icons(user: &mut User) -> Vec<Step> {
    if core::mem::replace(&mut user.local.caption_icons_loaded, true) { Vec::new() } else { vec![Step::Succeed] }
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
/// - 後: 付ける前に印が無かったか。題名の欄の無いウィンドウと無いウィンドウは何も変えずにどちらも偽 (guest/ownedpop.golden の pos.top、guest/oncecapframe.golden の bare)。システムメニューの無いものと、題名の欄にアイコンの無い道具のウィンドウ ([`super::frame::tool_window`]) はプロセスの印だけを付けて `first_in_window` は偽 (guest/oncecapframe.golden の first) @test(sake::guests menuicon::the_default_host_matches_windows) @test(sake::guests oncecapframe::the_default_host_matches_windows) @test(sake::guests vclform::the_default_host_matches_windows)
/// - 変える: user
///
/// 篩型で絞らない: ハンドルはどの値でも (印を付けるだけ)
#[flux_rs::spec(fn(&mut User, Hwnd) -> IconsAsked)]
pub(super) fn ask_icons_once(user: &mut User, handle: Hwnd) -> IconsAsked {
    let Some(window) = user.windows.get_mut(&handle).filter(|window| super::frame::captioned(window.style)) else {
        return IconsAsked::default();
    };
    let first_in_window = shows_icon(window.style) && !super::frame::tool_window(window.style, window.ex_style) && !core::mem::replace(&mut window.caption_icons_asked, true);
    IconsAsked { first_in_process: !core::mem::replace(&mut user.local.caption_icons_loaded, true), first_in_window }
}

/// 題名の欄のアイコンを探す段: WM_GETICON を ICON_SMALL2・ICON_SMALL・ICON_BIG の順に送り、ICON_SMALL2 に 0 でない答えが返れば
/// 後の二つを送らない。
///
/// # 契約
/// - 拒む: なし。ICON_SMALL にだけ 0 でない答えの返る手続きは、送った後で列が断る (Windows で測っていない)
/// - 後: 上の順の三つの段 @test(sake::guests qlieform::the_default_host_matches_windows) @test(sake::guests bgiwin::the_default_host_matches_windows) @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests dragaccept::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd) -> [Step; 3])]
pub(super) fn icon_steps(handle: Hwnd) -> [Step; 3] {
    let ask = |kind, check| Step::Send(Send { hwnd: handle, message: WM_GETICON, wparam: Param::Value(kind), lparam: Param::Value(0), check });
    [ask(ICON_SMALL2, Check::IconFound), ask(ICON_SMALL, Check::Equals(0)), ask(ICON_BIG, Check::Nothing)]
}

/// WM_STYLECHANGED の既定の処理が送るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StyleAnswer {
    /// 何も送らない。
    Nothing,
    /// 題名の欄のアイコンを尋ねる ([`ask_icons`])。
    AskIcons,
    /// メニューの行の WM_UAHINITMENU を送る。
    InitMenu,
}

/// WM_STYLECHANGED の既定の処理が送るもの。様式 (GWL_STYLE) も拡張様式 (GWL_EXSTYLE) も、値が変わっても変わらなくても同じ:
/// 題名の欄とメニューがある、アイコンを尋ねた後のウィンドウはメニューの行の WM_UAHINITMENU (guest/fullwin.golden の style・exstyle)。
/// 様式から題名の欄を除いた、メニューのあるウィンドウも同じ (guest/fullpop.golden の style)。
/// 題名の欄があってメニューの無いウィンドウは、まだ尋ねていなければアイコンを尋ねる (guest/dxutwin.golden の restyle・
/// ownedform.golden の exstyle・dragaccept.golden の on。もう尋ねたウィンドウは guest/sdlwindow.golden の setstyle)。題名の欄もメニューも無いウィンドウの拡張様式は、変わっても
/// 何も送らない (guest/oncecapstyle.golden の bare)。
///
/// # 契約
/// - 拒む: 様式と拡張様式の他の番号で値が変わるか、除いたのでない題名の欄の無いウィンドウの様式が変わるか、題名の欄が無くてメニューのあるウィンドウの拡張様式が変わるか、題名の欄があるか除いた、メニューのあるウィンドウがまだ尋ねていない (Windows で測っていない) ならその場合
/// - 後: 上の答え @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests ownedform::the_default_host_matches_windows) @test(sake::guests oncecapstyle::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows) @test(sake::guests fullpop::the_default_host_matches_windows) @kani(user_style_change_asks)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32, [u32; 2], bool, bool, bool) -> Result<StyleAnswer, User32Case>)]
pub(super) const fn style_change_answer(index: u32, [old, new]: [u32; 2], captioned: bool, menu: bool, asked: bool) -> Result<StyleAnswer, User32Case> {
    let same = old == new;
    if index != GWL_EXSTYLE && index != GWL_STYLE {
        return if same { Ok(StyleAnswer::Nothing) } else { Err(User32Case::StyleChangedOtherIndex) };
    }
    // 様式から題名の欄を除いた直後も、除く前と同じ。
    let captioned = captioned || (menu && index == GWL_STYLE && old & super::frame::WS_CAPTION == super::frame::WS_CAPTION);
    match (captioned, menu, asked) {
        (false, _, _) => if same || (!menu && index == GWL_EXSTYLE) { Ok(StyleAnswer::Nothing) } else { Err(User32Case::StyleChangedOtherWindow) },
        (true, true, false) => Err(User32Case::StyleChangedOtherWindow),
        (true, true, true) => Ok(StyleAnswer::InitMenu),
        (true, false, true) => Ok(StyleAnswer::Nothing),
        (true, false, false) => Ok(StyleAnswer::AskIcons),
    }
}

/// WM_STYLECHANGED の既定の処理: `lparam` の STYLESTRUCT を読み、[`style_change_answer`] の答えの段を送って 0。
///
/// # 契約
/// - 拒む: [`style_change_answer`] の拒む形なら `End`
/// - 後: 上の答え。STYLESTRUCT を読めなければアクセス違反 @test(sake::guests dragaccept::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows) @test(the_sdlwindow_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 尋ねた印を付けた後で列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, [u32; 2]) -> Result<Reply, End>)]
pub(super) fn style_changed(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, [wparam, lparam]: [u32; 2]) -> Result<Reply, End> {
    let at = ctx.at();
    let styles = match ctx.read_or_raise::<[u32; 2]>(Va::new(lparam))? {
        Ok(styles) => styles,
        Err(reply) => return Ok(reply),
    };
    let Some((style, menu, asked)) = ctx.dll().window(handle.0).map(|window| (window.style, window.menu.is_some(), window.caption_icons_asked)) else {
        return Ok(Reply::Return(0));
    };
    let captioned = super::frame::captioned(style);
    let steps = match style_change_answer(wparam, styles, captioned, menu, asked).map_err(|case| crate::win::api::unsupported(api, case))? {
        StyleAnswer::Nothing => return Ok(Reply::Return(0)),
        StyleAnswer::AskIcons => vec![Step::AskIcons(handle)],
        StyleAnswer::InitMenu => vec![super::menu::init::init_step(handle)],
    };
    seq::run(ctx, at.thread, steps, Done::Value(0))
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

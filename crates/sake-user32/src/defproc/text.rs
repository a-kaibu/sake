//! 題名を覚える既定の処理と、WM_WINDOWPOSCHANGING の既定の処理。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::TRUE;
use sake::win::ctx::Ctx;
use sake_num::{Absent, OrAbsent};
use sake_user32_core::defwindow::{Changing, changing_sizes};

use super::wide::{Copied, window_pos_flags, words};
use crate::api::WM_GETMINMAXINFO;
use crate::seq::{self, Check, Done, Param, Send, Step, Words};
use crate::{Encoding, Hwnd, User};
use sake_user32_core::wm::WM_NCUAHDRAWCAPTION;

/// DrawCaption の旗 DC_ACTIVE。
const DC_ACTIVE: u32 = 0x0001;
/// DrawCaption の旗 DC_TEXT。
const DC_TEXT: u32 = 0x0008;

/// 題名を `title` の文字列にする (NULL なら空)。
///
/// # 契約
/// - 拒む: [`crate::wintext::read_title`] の拒む題名、資源の番号の題名なら `End`
/// - 後: ウィンドウの題名を替えて TRUE。読めなければ access violation @test(sake::guests widewin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 文字列を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Hwnd, u32) -> Result<Reply, End>)]
fn set_title(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, handle: Hwnd, title: u32) -> Result<Reply, End> {
    let text = match crate::wintext::read_title(ctx, encoding, title)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if let Some(window) = ctx.dll_mut().windows.get_mut(handle) {
        window.text = text;
    }
    Ok(Reply::Return(TRUE))
}

/// DefWindowProcA(WM_WINDOWPOSCHANGING): [`changing_sizes`] が送ると言えば WM_GETMINMAXINFO を送り、答えの範囲に移す先の
/// 長方形を収める。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 送らなければ 0。送るなら WM_GETMINMAXINFO の列を始めて 0。WINDOWPOS を読めなければ access violation を上げる @test(sake::guests movewin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, Option<&Copied>) -> Result<Reply, End>)]
pub(super) fn window_pos_changing(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, lparam: u32, copied: Option<&Copied>) -> Result<Reply, End> {
    let at = ctx.at();
    let flags = match window_pos_flags(ctx, lparam, copied)? {
        Ok(flags) => flags,
        Err(raise) => return Ok(raise),
    };
    let style = ctx.dll().window(handle.0).map(|window| window.style).absent(Absent::NotFound, 0);
    if !changing_sizes(Changing { flags, style }) {
        return Ok(Reply::Return(0));
    }
    // 最小化するウィンドウも WM_GETMINMAXINFO を受けるが、長方形は追う大きさの範囲に収めない (guest/minimize.golden)。
    let check = if ctx.dll().iconics.minimized(handle) { Check::Nothing } else { Check::Track(handle) };
    seq::run(ctx, at.thread, vec![Step::Send(Send { hwnd: handle, message: WM_GETMINMAXINFO, wparam: Param::Value(0), lparam: Param::MinMax(handle), check })], Done::Value(0))
}

/// WM_NCCREATE の既定の処理: CREATESTRUCTA (`lparam`) の題名を覚える。
///
/// # 契約
/// - 拒む: [`set_title`] の拒むものなら `End`
/// - 後: 題名を覚えて TRUE。CREATESTRUCTA を読めなければ access violation を上げる @test(sake::guests window::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 題名を読むためにゲストのメモリを借りた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Hwnd, u32, Option<&Copied>) -> Result<Reply, End>)]
pub(super) fn create_title(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, handle: Hwnd, lparam: u32, copied: Option<&Copied>) -> Result<Reply, End> {
    let fields = match words::<12>(ctx, lparam, copied)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    let [_, _, _, _, _, _, _, _, _, title, _, _] = fields;
    set_title(ctx, encoding, handle, title)
}

/// WM_SETTEXT の既定の処理。
///
/// 題名の見える (見えて題名の枠を持つ) ウィンドウには WM_NCUAHDRAWCAPTION を送る (Windows 実機 guest/sdlwindow.golden)。
///
/// # 契約
/// - 拒む: [`set_title`] の拒むものなら `End`
/// - 後: 題名を覚えて TRUE。題名の見えるウィンドウには WM_NCUAHDRAWCAPTION を送ってから TRUE @test(sake::guests sdlwindow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 題名を覚えた後で送れずに止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn set_text(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, handle: Hwnd, lparam: u32) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let reply = set_title(ctx, encoding, handle, lparam)?;
    let shown = ctx.dll().window(handle.0).is_some_and(|window| window.visible() && window.style & crate::frame::WS_CAPTION == crate::frame::WS_CAPTION);
    // wparam は DrawCaption の旗: 題名の文字 (DC_TEXT) と、活性なら DC_ACTIVE (Windows 実機で 9)。
    let active = ctx.dll().desktop.activation.active() == Some(handle) && !ctx.dll().desktop.activation.behind();
    let flags = DC_TEXT | if active { DC_ACTIVE } else { 0 };
    match reply {
        Reply::Return(TRUE) if shown => seq::run(ctx, thread, vec![Step::Send(Send::values(handle, Words { message: WM_NCUAHDRAWCAPTION, wparam: flags, lparam: 0 }))], Done::Value(TRUE)),
        Reply::Return(value) => Ok(Reply::Return(value)),
        reply @ (Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_)) => Ok(reply),
    }
}

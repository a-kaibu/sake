//! メニューの行を並べ始める WM_UAHINITMENU の段と、その既定の処理の答え。
//!
//! 題名の欄のあるウィンドウの生きているメニューの答えは 1、ウィンドウのメニューのまま DestroyMenu で壊されて行だけ残ったメニュー
//! (Windows 実機 guest/formbar.golden) と、題名の欄の無いウィンドウ (guest/fullpop.golden の style・topmost) の答えは 0。

use super::{LAYOUT, WM_UAHINITMENU};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::frame::captioned;
use crate::win::user32::seq::{Check, Param, Send, Step};
use crate::win::user32::{Hwnd, User, Window};

/// 様式 `style` のウィンドウの、生きている (`alive`) か壊されたメニューの WM_UAHINITMENU の、既定の処理の答え。
///
/// # 契約
/// - 後: 題名の欄があってメニューが生きていれば 1、他は 0 @kani(user_menu_init_answer) @test(sake::guests formbar::the_default_host_matches_windows) @test(sake::guests fullpop::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, bool) -> u32)]
pub(super) const fn answer(style: u32, alive: bool) -> u32 {
    if captioned(style) && alive { 1 } else { 0 }
}

/// ウィンドウ `hwnd` へ送った WM_UAHINITMENU の答えを確かめる。
///
/// # 契約
/// - 拒む: 答えがウィンドウのメニューの [`answer`] でなければ `End` (手続きが既定の処理と違う答えを返した)
/// - 後: 何も変えない @test(sake::guests formbar::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&User, Hwnd, u32) -> Result<(), End>)]
pub(in crate::win::user32) fn check_init(user: &User, hwnd: Hwnd, result: u32) -> Result<(), End> {
    let expected = user.window(hwnd.0).and_then(|window| Some(answer(window.style, user.menus.get(window.menu.as_ref()?.handle).is_some())));
    if expected.is_none_or(|expected| expected == result) { Ok(()) } else { Err(unsupported(LAYOUT, User32Case::MenuInitAnswer)) }
}

/// ウィンドウ `hwnd` の WM_UAHINITMENU の既定の処理。題名の欄の無いウィンドウの行は並べた印を忘れる (様式から題名の欄を除いた後の
/// 旗は 0xa10 から 0x210 になる。Windows 実機 guest/fullpop.golden の topmost)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: UAHMENU の最初の語のメニューの [`answer`] (無いウィンドウは 0)。壊されたメニューなら最後のエラーを 0 にする。読めなければ access violation @test(sake::guests formbar::the_default_host_matches_windows) @test(sake::guests fullpop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並べた印を忘れた後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(in crate::win::user32) fn init_menu(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, lparam: u32) -> Result<Reply, End> {
    let handle = match ctx.read_or_raise::<u32>(Va::new(lparam))? {
        Ok(handle) => handle,
        Err(reply) => return Ok(reply),
    };
    let Some(style) = ctx.dll().window(hwnd.0).map(|window| window.style) else { return Ok(Reply::Return(0)) };
    let alive = ctx.dll().menus.get(handle).is_some();
    if !captioned(style) && let Some(menu) = ctx.dll_mut().menus.get_mut(handle) {
        menu.bar.laid_out = false;
    }
    if !alive {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(answer(style, alive)))
}

/// ウィンドウの今のメニューの行の WM_UAHINITMENU を送る段。
///
/// # 契約
/// - 後: `hwnd` への上の段 (答えは [`answer`]) @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests formmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd) -> Step)]
pub(in crate::win::user32) const fn init_step(hwnd: Hwnd) -> Step {
    Step::Send(Send { hwnd, message: WM_UAHINITMENU, wparam: Param::Value(0), lparam: Param::MenuInit(hwnd), check: Check::MenuInit(hwnd) })
}

/// ウィンドウ `window` にメニューの行があるか。項目の無いメニューは行を作らない (Windows 実機 guest/vclform.golden の
/// nccreate.setmenu.empty・menu.empty: クライアントは題名の欄のすぐ下から始まり、WM_UAHINITMENU も来ない)。
///
/// # 契約
/// - 後: メニューがあって項目があれば真。壊されたメニューも、行に残した項目があれば真 @test(sake::guests vclform::the_default_host_matches_windows) @test(sake::guests formbar::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, &Window) -> bool)]
pub(in crate::win::user32) fn has_row(user: &User, window: &Window) -> bool {
    window.menu.as_ref().is_some_and(|menu| user.menus.bar(menu.handle).is_some_and(|found| !found.items.is_empty()))
}

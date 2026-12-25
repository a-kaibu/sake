//! メニューの行を並べ始める WM_UAHINITMENU の段と、その既定の処理の答え。
//!
//! 生きているメニューの答えは 1、ウィンドウのメニューのまま DestroyMenu で壊されて行だけ残ったメニューの答えは 0 (Windows 実機
//! guest/formbar.golden)。

use super::{LAYOUT, Menus, WM_UAHINITMENU};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::seq::{Check, Param, Send, Step};
use crate::win::user32::{Hwnd, User, Window};

/// WM_UAHINITMENU の既定の処理の答え。
const INIT_RESULT: u32 = 1;

/// UAHMENU のメニュー `menu` の WM_UAHINITMENU の、既定の処理の答え。
///
/// # 契約
/// - 後: 生きているメニューなら [`INIT_RESULT`]、壊されたメニュー (行だけ残ったもの) なら 0 @test(sake::guests formbar::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Menus, u32) -> u32)]
fn init_answer(menus: &Menus, menu: u32) -> u32 {
    if menus.get(menu).is_some() { INIT_RESULT } else { 0 }
}

/// ウィンドウ `hwnd` へ送った WM_UAHINITMENU の答えを確かめる。
///
/// # 契約
/// - 拒む: 答えがウィンドウのメニューの [`init_answer`] でなければ `End` (手続きが既定の処理と違う答えを返した)
/// - 後: 何も変えない @test(sake::guests formbar::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&User, Hwnd, u32) -> Result<(), End>)]
pub(in crate::win::user32) fn check_init(user: &User, hwnd: Hwnd, result: u32) -> Result<(), End> {
    let expected = user.window(hwnd.0).and_then(|window| window.menu.as_ref()).map(|menu| init_answer(&user.menus, menu.handle));
    if expected.is_none_or(|expected| expected == result) { Ok(()) } else { Err(unsupported(LAYOUT, User32Case::MenuInitAnswer)) }
}

/// WM_UAHINITMENU の既定の処理。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: UAHMENU の最初の語のメニューの [`init_answer`]。壊されたメニューなら最後のエラーを 0 にする。読めなければ access violation @test(sake::guests formbar::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32) -> Result<Reply, End>)]
pub(in crate::win::user32) fn init_menu(ctx: &mut Ctx<'_, '_, User>, lparam: u32) -> Result<Reply, End> {
    let menu = match ctx.read_or_raise::<u32>(Va::new(lparam))? {
        Ok(menu) => menu,
        Err(reply) => return Ok(reply),
    };
    let answer = init_answer(&ctx.dll().menus, menu);
    if answer == 0 {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(answer))
}

/// ウィンドウの今のメニューの行の WM_UAHINITMENU を送る段。
///
/// # 契約
/// - 後: `hwnd` への上の段 (答えは [`INIT_RESULT`]) @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests formmenu::the_default_host_matches_windows)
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

//! 平らなスクロールバーの関数が user32 に任せる呼び出し。

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake_comctl32_core::flat::calls::ScrollCall;
use sake_winapi::guest::Va;
use sake::win::args::Hwnd;
use sake::win::args::{Bool32, ScrollBar};

use crate::Comctl32;
use sake_user32::User;
use sake_user32::scroll;

/// user32 にウィンドウの標準のスクロールバーの範囲を置かせる (SetScrollInfo の処理。`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: [`sake_user32::scroll::place_range`] の拒むもの
/// - 後: 範囲を置いて最後のエラーを決める列を始める答え @test(sake::guests flatsb::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End>)]
pub(crate) fn set_scroll_info(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, (hwnd, bar, info, redraw): (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End> {
    sake_user32::scroll::place_range(&mut ctx.on::<User>(), api, (hwnd, bar, info, redraw))
}

/// user32 にウィンドウの標準のスクロールバーの位置を尋ねる (GetScrollPos の処理。`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: [`sake_user32::scroll::position`] の拒むもの
/// - 後: 位置と最後のエラーを決めた答え @test(sake::guests qlieform::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, (Hwnd, ScrollBar)) -> Result<Reply, End>)]
pub(crate) fn scroll_pos(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, args: (Hwnd, ScrollBar)) -> Result<Reply, End> {
    sake_user32::scroll::position(&mut ctx.on::<User>(), api, args)
}

/// `call` を user32 の同じ名前の関数の処理にする。
///
/// # 契約
/// - 拒む: user32 の関数の拒むもの
/// - 後: user32 の関数の答え @test(sake::guests flatinfo6::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, ScrollCall) -> Result<Reply, End>)]
pub(crate) fn scroll_call(ctx: &mut Ctx<'_, '_, Comctl32>, call: ScrollCall) -> Result<Reply, End> {
    let ctx = &mut ctx.on::<User>();
    match call {
        ScrollCall::Info(args) => scroll::get_info(ctx, "FlatSB_GetScrollInfo", args),
        ScrollCall::SetPos(args) => scroll::set_pos(ctx, "FlatSB_SetScrollPos", args),
        ScrollCall::Range(args) => scroll::get_range(ctx, "FlatSB_GetScrollRange", args),
        ScrollCall::SetRange(args) => scroll::set_range(ctx, "FlatSB_SetScrollRange", args),
        ScrollCall::Show(args) => scroll::show_bar(ctx, "FlatSB_ShowScrollBar", args),
        ScrollCall::Enable(args) => scroll::enable_bar(ctx, "FlatSB_EnableScrollBar", args),
    }
}

//! 平らなスクロールバーの関数が user32 に任せる呼び出し。

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake_comctl32_core::flat::calls::ScrollCall;

use crate::Comctl32;
use sake_user32::User;
use sake_user32::scroll;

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

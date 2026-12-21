//! comctl32 が他の DLL とプロセス全体に頼むこと。comctl32 の処理の関数が自分の状態 ([`super::Comctl32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::Reply;
use crate::win::ctx::Ctx;

use super::Comctl32;

/// user32 にウィンドウの標準のスクロールバーの範囲を置かせる (SetScrollInfo の処理。`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: [`crate::win::user32::scroll::set_scroll_info`] の拒むもの
/// - 後: 範囲を置いて最後のエラーを決める列を始める答え @test(sake::guests flatsb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 範囲を替えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (user32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_scroll_info(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::user32::scroll::set_scroll_info(&mut Ctx::new(win, env, at), api, args)
}

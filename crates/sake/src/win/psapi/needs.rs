//! psapi がプロセス全体に頼むこと。psapi の処理の関数がプロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ
//! (規則 ctx-needs)。

use super::Psapi;
use crate::end::End;
use crate::win::ctx::Ctx;

/// プロセスに読み込まれているモジュールの基底の一覧 ([`crate::win::Windows::module_bases`])。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::module_bases`] の拒むもの
/// - 後: 読み込まれているモジュールの基底 @test(sake::guests procmods::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表の DLL のページを置く途中で止まる
///
/// 篩型で絞らない: 基底はどの番地でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Psapi>, &str) -> Result<Vec<u32>, End>)]
pub(super) fn module_bases(ctx: &mut Ctx<'_, '_, Psapi>, api: &'static str) -> Result<Vec<u32>, End> {
    let (win, env) = ctx.whole();
    win.module_bases(env, api)
}

//! shell32 が他の DLL とプロセス全体に頼むこと。shell32 の処理の関数が自分の状態 ([`super::Shell32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ole32::malloc;

use super::Shell32;

/// プロセスにただ一つの IMalloc (ole32 の CoGetMalloc と同じもの、guest/shmalloc.golden の get.co_same)。
///
/// # 契約
/// - 拒む: 区画を作れなければ `End` (尽きれば `Limit`)
/// - 後: ole32 の IMalloc の番地 (無ければ作る) @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (載せるだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>) -> Result<u32, End>)]
pub(super) fn the_malloc(ctx: &mut Ctx<'_, '_, Shell32>) -> Result<u32, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    malloc::the_malloc(&mut Ctx::new(win, env, at))
}

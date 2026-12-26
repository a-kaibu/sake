//! usp10 が他の DLL とプロセス全体に頼むこと。usp10 の処理の関数が自分の状態 ([`super::Usp10`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake::end::End;
use sake::guest::{PageLen, Va};
use sake::win::ctx::Ctx;
use sake::win::kernel32::vm::Origin;

use super::Usp10;

/// 文字の種類の表と SCRIPT_CACHE を置く領域 (粒度一つ) をゲストのメモリに確保する (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
/// - 後: 確保した領域の先頭 @test(sake::guests dxfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (確保するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>) -> Result<Va, End>)]
pub(super) fn allocate_tables(ctx: &mut Ctx<'_, '_, Usp10>) -> Result<Va, End> {
    let (win, env) = ctx.whole();
    win.allocate(env, PageLen::GRANULE, Origin::ScriptTables)?.map_err(End::Limit)
}

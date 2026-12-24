//! シェルの割り当て器 (shell32 の `SHGetMalloc`)。
//!
//! Windows 実機 (guest/shmalloc.golden) で測った: S_OK で、ole32 の CoGetMalloc(1) と同じ一つの IMalloc を書く。最後の
//! エラーは変えない。IMalloc の各関数は ole32 の [`crate::win::ole32::malloc`]。

use crate::guest::Va;
use crate::win::api::{Api, api};
use crate::win::ole32::com::{S_OK, com_out};
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::shell32::Shell32;
use crate::end::End;

/// シェルの割り当て器の関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "SHGetMalloc", typed sh_get_malloc, loads ShellMalloc),
];

/// # 契約
/// - 拒む: NULL か書けない出力先なら `End`。区画が尽きれば `Limit`
/// - 後: プロセスにただ一つの IMalloc を出力先へ書いて S_OK。最後のエラーは変えない @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — IMalloc を作った後で書けずに止まる (IMalloc は残る)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Va,)) -> Result<Reply, End>)]
fn sh_get_malloc(ctx: &mut Ctx<'_, '_, Shell32>, (out,): (Va,)) -> Result<Reply, End> {
    let malloc = super::needs::the_malloc(ctx)?;
    com_out(ctx.process(), ctx.env(), "SHGetMalloc", out.get(), &malloc.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

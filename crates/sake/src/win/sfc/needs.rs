//! sfc が他の DLL とプロセス全体に頼むこと。sfc の処理の関数がプロセスの核の外へ手を伸ばすのは、
//! ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::folders::{Chars, Named};

use super::Sfc;

/// UTF-16 の名前の引数 `name` を読み、kernel32 の今のディレクトリから記憶域の道筋にする。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` の拒む名前なら `End`
/// - 後: 道筋。誤りのある名前は `Fail`、読めなければ access violation の `Raise` @test(sake::guests instcalls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる (ゲストのメモリは読むだけ)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Sfc>, &str, u32) -> Result<Named, End>)]
pub(super) fn read_path(ctx: &mut Ctx<'_, '_, Sfc>, api: &'static str, name: u32) -> Result<Named, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::kernel32::folders::read_path_in(&mut Ctx::new(win, env, at), api, name, Chars::Wide)
}

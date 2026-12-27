//! crypt32 が他の DLL とプロセス全体に頼むこと。crypt32 の処理の関数が自分の状態 ([`super::Crypt32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake_kernel32::folders::{Chars, Named};

use super::Crypt32;

/// 名前の引数 `name` (`chars` の文字) を読み、kernel32 の今のディレクトリから記憶域の道筋にする。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` の拒む名前なら `End`
/// - 後: 道筋。誤りのある名前は `Fail`、読めなければ access violation の `Raise` @test(sake::guests sigquery::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる (ゲストのメモリは読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, &str, u32, Chars) -> Result<Named, End>)]
pub(super) fn read_path(ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, name: u32, chars: Chars) -> Result<Named, End> {
    sake_kernel32::folders::read_path_in(&mut ctx.base(), api, name, chars)
}

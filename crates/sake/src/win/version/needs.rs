//! version が他の DLL とプロセス全体に頼むこと。version の処理の関数がプロセスの核の外へ手を伸ばすのは、
//! ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::host::HostPath;
use crate::win::kernel32::file::{Started, Unstarted};
use crate::win::kernel32::folders::{Chars, Named};

use super::Version;

/// 名前の引数 `name` (`chars` の文字) を読み、kernel32 の今のディレクトリから記憶域の道筋にする。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` の拒む名前なら `End`
/// - 後: 道筋。誤りのある名前は `Fail`、読めなければ access violation の `Raise` @test(sake::guests krkrpaths::the_default_host_matches_windows) @test(sake::guests verw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる (ゲストのメモリは読むだけ)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Version>, &str, u32, Chars) -> Result<Named, End>)]
pub(super) fn read_path(ctx: &mut Ctx<'_, '_, Version>, api: &'static str, name: u32, chars: Chars) -> Result<Named, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::kernel32::folders::read_path_in(&mut Ctx::new(win, env, at), api, name, chars)
}

/// kernel32 の覚えている実行ファイルのファイルの名前 (パスの最後の部分)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 実行ファイルのパスの最後の部分 @test(sake::guests krkrpaths::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn exe_file_name(ctx: &Ctx<'_, '_, Version>) -> String {
    ctx.view().exe_file_name().to_owned()
}

/// 道筋 `path` のファイル全体の読み込みを始める (kernel32 の [`read_whole`](crate::win::kernel32::file::read_whole))。
///
/// # 契約
/// - 拒む: kernel32 の `read_whole` の拒むものなら `End`
/// - 後: kernel32 の `read_whole` の答え @test(sake::guests verother::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 開いた後で止まる
///
/// 篩型で絞らない: 道筋はどの値でも (記憶域へ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Version>, &HostPath) -> Result<Result<Started, Unstarted>, End>)]
pub(super) fn read_file(ctx: &mut Ctx<'_, '_, Version>, path: &HostPath) -> Result<Result<Started, Unstarted>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::kernel32::file::read_whole(&mut Ctx::new(win, env, at), path)
}

/// 全体を読んだ要求の終端 `outcome` と中身 `data` から読んだバイト (kernel32 の
/// [`whole_bytes`](crate::win::kernel32::file::whole_bytes))。
///
/// # 契約
/// - 拒む: kernel32 の `whole_bytes` の拒むものなら `End`
/// - 後: kernel32 の `whole_bytes` の答え (`expected` はファイルの表の長さ) @test(sake::guests verother::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (切り出すだけ)
#[flux_rs::spec(fn(kome::IoOutcome, u64, &[u8]) -> Result<Option<&[u8]>, End>)]
pub(super) fn whole_file(outcome: kome::IoOutcome, expected: u64, data: &[u8]) -> Result<Option<&[u8]>, End> {
    crate::win::kernel32::file::whole_bytes(outcome, expected, data)
}

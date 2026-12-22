//! version が他の DLL とプロセス全体に頼むこと。version の処理の関数がプロセスの核の外へ手を伸ばすのは、
//! ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;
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

/// shell32 に、版の情報の名前を比べたことを知らせる (文書のフォルダーの初めの問い合わせの最後のエラーが変わる、
/// guest/krkrpaths.golden の personal)。
///
/// # 契約
/// - 後: 文書と利用者のデータの組を尋ねたことになる @test(sake::guests krkrpaths::the_default_host_matches_windows)
/// - 変える: ctx
#[flux_rs::spec(fn(&mut Ctx<Version>))]
pub(super) const fn names_compared(ctx: &mut Ctx<'_, '_, Version>) {
    let (win, _) = ctx.whole();
    win.shell32.lookups.names_compared();
}

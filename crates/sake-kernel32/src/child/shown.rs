//! shell32 の `ShellExecute` の類が頼む起動。

use sake::end::End;
use sake::host::HostPath;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::child::{Answer, Handover};

use super::{Given, start_launch};

/// `ShellExecute` が起こすものの渡し方。
#[derive(Clone, Debug)]
pub struct Shown {
    /// 管理者に上げるか (動詞 runas)。
    pub elevated: bool,
    /// 子の現在のディレクトリ。
    pub directory: HostPath,
    /// 子の起動の情報の表示の指定。
    pub show: u16,
}

/// shell32 の `ShellExecute` の類が見つけたファイル `path` をコマンド行 `command` で起こす。
///
/// # 契約
/// - 拒む: [`start_launch`] の拒むもの
/// - 後: 無いファイルなら `None`。他は読み込みを出してスレッドを止め、読み終えたら子を起こして `answer` の形で答える (guest/shellrun.golden、guest/runas.golden) @test(sake::guests shellrun::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &HostPath, &[u16], Answer, Shown) -> Result<Option<Reply>, End>)]
pub fn shell_launch(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath, command: &[u16], answer: Answer, shown: Shown) -> Result<Option<Reply>, End> {
    let Shown { elevated, directory, show } = shown;
    let given = Given { elevated, handover: Handover::default(), directory: Some(directory), show: Some(show) };
    start_launch(ctx, answer.api(), path, Some(command), answer, given)
}

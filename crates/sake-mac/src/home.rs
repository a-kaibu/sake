//! 始めのファイルの層: 普通の利用者の空のディレクトリと、標準の記述子。

use sake_files::store::InMemory;
use sake_files::{Access, Failure, Files, Identity, Process, Rules, Start, Time};

use crate::calls::{ERROR, INPUT, OUTPUT};

/// メモリの中のファイルの大きさの上限 (バイト)。
const FILES_MAX: u64 = 1 << 30;

/// 始めの利用者とディレクトリ。macOS の最初の利用者 (501、グループ 20) と、その利用者だけのディレクトリ。
const HOME: Start = Start { process: Process(2), identity: Identity { user: 501, group: 20 }, root: Identity { user: 501, group: 20 }, mode: 0o700, mask: 0o022, descriptors: 256, now: Time { seconds: 0, nanos: 0 } };

/// 標準入力・標準出力・標準エラー出力だけが開いた、空のファイルの層。作ったファイルはメモリの中だけにある。
///
/// # 契約
/// - 拒む: 標準の記述子を開けなければ `Failure`
/// - 後: 記述子 0 は読むだけ、1 と 2 は書くだけで開いている @test(sake-cli::cli a_mac_command_runs_with_its_arguments)
pub fn files() -> Result<Files<InMemory>, Failure> {
    let mut files = Files::new(Rules::MACOS, HOME, InMemory::new(FILES_MAX));
    for (fd, outside, access) in [(0, INPUT, Access::Read), (1, OUTPUT, Access::Write), (2, ERROR, Access::Write)] {
        files.attach(fd, outside, access)?;
    }
    Ok(files)
}

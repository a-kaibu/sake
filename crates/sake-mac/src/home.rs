//! 始めのファイルの層: 装置 (`/dev`)、普通の利用者の空の作業ディレクトリと、標準の記述子。

use sake_files::store::InMemory;
use sake_files::{Access, Failure, Files, Hosted, Identity, Path, Process, Rules, Start, Time};

use crate::calls::{ERROR, INPUT, OUTPUT};

/// メモリの中のファイルの大きさの上限 (バイト)。
const FILES_MAX: u64 = 1 << 30;

/// 始めの利用者とディレクトリ。macOS の最初の利用者 (501、グループ 20) と、その利用者だけのディレクトリ。
const HOME: Start = Start { process: Process(2), identity: Identity { user: 501, group: 20 }, root: Identity { user: 501, group: 20 }, mode: 0o700, mask: 0o022, descriptors: 256, now: Time { seconds: 0, nanos: 0 } };

/// 始めの作業ディレクトリ。
const WORKING: &[u8] = b"/Users/sake";

/// 装置の持ち主。
const SYSTEM: Identity = Identity { user: 0, group: 0 };

/// 標準入力・標準出力・標準エラー出力だけが開いた、ファイルの層。作業ディレクトリは空で、作ったファイルはメモリの中だけにある。
///
/// # 契約
/// - 拒む: 標準の記述子を開けなければ `Failure`
/// - 後: 記述子 0 は読むだけ、1 と 2 は書くだけで開いている @test(sake-cli::cli a_mac_command_runs_with_its_arguments)
/// - 後: `/dev/null` などの装置があり、作業ディレクトリは空の `/Users/sake` @test(sake-mac::home the_working_directory_is_empty_and_devices_exist)
pub fn files() -> Result<Files<InMemory>, Failure> {
    let mut files = Files::new(Rules::MACOS, HOME, InMemory::new(FILES_MAX));
    for directory in [b"/Users".as_slice(), WORKING] {
        files.make_directory(Path::here(directory), 0o755)?;
    }
    files.enter(Path::here(WORKING))?;
    files.show_devices(SYSTEM)?;
    for (fd, outside, access) in [(0, INPUT, Access::Read), (1, OUTPUT, Access::Write), (2, ERROR, Access::Write)] {
        files.attach(fd, outside, access)?;
    }
    Ok(files)
}

/// ホストの渡すもの (ゲストに読ませるファイルなど) を、根からの名前 `path` に、利用者の持ち物として置く。
///
/// # 契約
/// - 拒む: [`Files::host_put`] と同じ
/// - 後: `path` は `what` のもの @test(sake-mac::home the_host_puts_files_the_user_owns)
pub fn put(files: &mut Files<InMemory>, path: &[u8], what: Hosted<'_>) -> Result<(), Failure> {
    files.host_put(path, HOME.identity, what)
}

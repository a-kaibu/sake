//! 本物の macOS との照合と DST が共に使う、始めのファイルの層。

use sake_files::store::Store;
use sake_files::{Access, Files, Identity, Process, Rules, Start, Time};
use sake_mac::calls::{ERROR, INPUT, OUTPUT};

/// 権限 0700 の空のディレクトリに居る普通の利用者のファイルを、内容の置き場所 `store` の上に作る。記述子 0・1・2 は端の開いた外の口。
pub fn files_on<S: Store>(store: S) -> Files<S> {
    let start = Start { process: Process(2), identity: Identity { user: 501, group: 20 }, root: Identity { user: 501, group: 0 }, mode: 0o700, mask: 0o022, descriptors: 64, now: Time::default() };
    let mut files = Files::new(Rules::MACOS, start, store);
    for (fd, outside, access) in [(0, INPUT, Access::Read), (1, OUTPUT, Access::Write), (2, ERROR, Access::Write)] {
        files.attach(fd, outside, access).unwrap();
    }
    files
}

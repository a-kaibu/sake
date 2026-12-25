//! 本物の macOS との照合が共に使う、始めのファイルの層と、答えの書き方。

use std::fmt::Write as _;

use sake_files::store::InMemory;
use sake_files::{Access, Files, Identity, Process, Rules, Start, Time};
use sake_mac::calls::{ERROR, INPUT, OUTPUT};

/// 権限 0700 の空のディレクトリに居る普通の利用者。記述子 0・1・2 は端の開いた外の口。
pub fn files() -> Files<InMemory> {
    let start = Start { process: Process(2), identity: Identity { user: 501, group: 20 }, root: Identity { user: 501, group: 0 }, mode: 0o700, mask: 0o022, descriptors: 64, now: Time::default() };
    let mut files = Files::new(Rules::MACOS, start, InMemory::new(1 << 24));
    for (fd, outside, access) in [(0, INPUT, Access::Read), (1, OUTPUT, Access::Write), (2, ERROR, Access::Write)] {
        files.attach(fd, outside, access).unwrap();
    }
    files
}

/// 記録の中の、バイト列の書き方。
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap();
        text
    })
}

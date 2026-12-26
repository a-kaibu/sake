//! 本物の macOS との照合が共に使う、始めのファイルの層と、答えの書き方。

use std::fmt::Write as _;

use sake_files::Files;
use sake_files::store::InMemory;

mod start;

pub use start::files_on;

/// 権限 0700 の空のディレクトリに居る普通の利用者。記述子 0・1・2 は端の開いた外の口。
pub fn files() -> Files<InMemory> {
    files_on(InMemory::new(1 << 24))
}

/// 記録の中の、バイト列の書き方。
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap();
        text
    })
}

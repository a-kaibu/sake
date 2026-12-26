//! 動的リンクの実行ファイルを、参照実行器で終わりまで動かす。

use sake_core::exec::Reference;
use sake_files::Path;
use sake_host_fake::{Behavior, FakeHost};
use sake_mac::end::End;
use sake_mac::input::Whole;
use sake_mac::run::{Options, run};
use sake_mac::stack::Contents;

use super::common::files;

/// `path` の実行ファイル `file` を `arguments` で動かした終わり方と出力。`input` は標準入力の全て。
pub fn execute(file: &[u8], path: &[u8], arguments: &[&[u8]], input: &[u8]) -> (End, Vec<u8>) {
    let mut host = FakeHost::new(Behavior::default());
    let contents = Contents { path, arguments, environment: &[] };
    let mut files = files();
    // (ストリームの場合は、macOS と同じ /private/tmp にファイルを作る)
    for directory in ["/private", "/private/tmp"] {
        files.make_directory(Path::here(directory.as_bytes()), 0o777).unwrap();
    }
    let outcome = run(&mut host, &mut Whole(input), &mut Reference, &mut files, file, contents, Options { step_limit: 10_000_000, ..Options::default() });
    (outcome.end, host.stdout().to_vec())
}

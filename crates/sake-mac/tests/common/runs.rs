//! 動的リンクの実行ファイルを、参照実行器で終わりまで動かす。

use sake_files::{Hosted, Identity, Path, Stamp};
use sake_host_fake::{Behavior, FakeHost};
use sake_mac::Remembering;
use sake_mac::end::End;
use sake_mac::input::Whole;
use sake_mac::run::{Options, run};
use sake_mac::stack::Contents;

use super::common::files;

/// `path` の実行ファイル `file` を `arguments` で動かした終わり方と出力。`input` は標準入力の全て。
pub fn execute(file: &[u8], path: &[u8], arguments: &[&[u8]], input: &[u8]) -> (End, Vec<u8>) {
    let (end, out, _) = execute_both(file, path, arguments, input);
    (end, out)
}

/// [`execute`] と同じく動かし、標準エラー出力も返す。
pub fn execute_both(file: &[u8], path: &[u8], arguments: &[&[u8]], input: &[u8]) -> (End, Vec<u8>, Vec<u8>) {
    let mut host = FakeHost::new(Behavior::default());
    let contents = Contents { path, arguments, environment: &[] };
    let mut files = files();
    // (ストリームの場合は、macOS と同じ /private/tmp にファイルを作る)
    // (ファイルの系の上限の場合は、記録した macOS にある /usr と /dev/null を聞く)
    for directory in ["/private", "/private/tmp", "/private/var", "/private/var/tmp", "/usr"] {
        files.make_directory(Path::here(directory.as_bytes()), 0o777).unwrap();
    }
    // (macOS の根の二つのリンク)
    for (to, at) in [("private/tmp", "/tmp"), ("private/var", "/var")] {
        files.make_link(to.as_bytes(), Path::here(at.as_bytes())).unwrap();
    }
    files.show_devices(Identity { user: 0, group: 0 }).unwrap();
    // (自分を起動し直すプログラムのために、実行ファイルを引ける所に置く)
    files.host_put(path, Identity { user: 501, group: 20 }, Hosted::Program(file, Stamp::Now)).unwrap();
    let outcome = run(&mut host, &mut Whole(input), &mut Remembering::default(), &mut files, file, contents, Options { step_limit: 40_000_000, ..Options::default() });
    (outcome.end, host.stdout().to_vec(), host.stderr().to_vec())
}

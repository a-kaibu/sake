//! コマンド (Mac と Linux) を動かす試験が共に使う、試験のディレクトリと JavaScript の台本の実行。

use std::path::PathBuf;
use std::process::Command;

use crate::common::{repository, url, wasm};

/// 試験の名前のディレクトリ。
pub fn empty(name: &str) -> PathBuf {
    let dir = repository().join("target/node-test").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// JavaScript の `script` を、node/sake.mjs の URL、sake_node.wasm、`args` を引数にして動かした標準出力。
pub fn script(script: &str, args: &[&std::ffi::OsStr]) -> String {
    let output = Command::new("node").args(["--input-type=module", "-e", script]).arg(url(&repository().join("node/sake.mjs"))).arg(wasm()).args(args).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

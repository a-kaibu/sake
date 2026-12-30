//! `sake` コマンドを起動して終了コードを確かめる。

use std::process::Command;

pub fn sake(args: &[&std::ffi::OsStr]) -> std::io::Result<std::process::Output> {
    Command::new(env!("CARGO_BIN_EXE_sake")).args(args).output()
}

/// `sake` を引数 `args` で動かし、終了コードが `code` であることを確かめる (違えば標準エラーを見せる)。
pub fn exits(args: &[&std::ffi::OsStr], code: i32) -> std::io::Result<std::process::Output> {
    let output = sake(args)?;
    assert_eq!(output.status.code(), Some(code), "{}", String::from_utf8_lossy(&output.stderr));
    Ok(output)
}

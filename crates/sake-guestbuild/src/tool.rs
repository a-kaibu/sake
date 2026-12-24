//! 開発の道具のコマンドに共通の部分。

use std::path::Path;
use std::process::ExitCode;

/// 道筋 `path` を扱えなかった誤りの説明。
pub fn at(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |error| format!("{}: {error}", path.display())
}

/// 道具 `name` を、引数を `answer` に渡して動かす。確かめたことが成り立てば 0、成り立たなければ 1、確かめられなければ理由を書いて 2 で終わる。
pub fn main(name: &str, answer: impl FnOnce(&[&str]) -> Result<bool, String>) -> ExitCode {
    let args: Result<Vec<String>, _> = std::env::args_os().skip(1).map(std::ffi::OsString::into_string).collect();
    let answered = args.map_err(|_| "引数が UTF-8 でない".to_owned()).and_then(|args| answer(&args.iter().map(String::as_str).collect::<Vec<_>>()));
    match answered {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            eprintln!("{name}: {why}");
            ExitCode::from(2)
        }
    }
}

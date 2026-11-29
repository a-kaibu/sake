//! ゲストを動かし、終了コードを 32 ビットの符号なしの十進で標準出力へ書く。CI の Windows のジョブが使う
//! (bash の `$?` は下位 8 ビットしか持たず、処理されなかった例外の番号 STATUS_* を比べられない)。
//!
//! 使い方: `exit-code <実行ファイル> <標準出力のファイル> <標準エラーのファイル>`。実行ファイルの
//! ディレクトリで動かす。

use std::fs::File;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [exe, stdout, stderr] = args.as_slice() else {
        eprintln!("使い方: exit-code <実行ファイル> <標準出力のファイル> <標準エラーのファイル>");
        return ExitCode::from(2);
    };
    let (Ok(stdout), Ok(stderr)) = (File::create(stdout), File::create(stderr)) else {
        eprintln!("exit-code: 出力のファイルを作れない");
        return ExitCode::from(2);
    };
    let Ok(exe) = std::path::absolute(exe) else {
        eprintln!("exit-code: 実行ファイルのパスを決められない");
        return ExitCode::from(2);
    };
    let mut command = Command::new(&exe);
    if let Some(dir) = exe.parent() {
        command.current_dir(dir);
    }
    match command.stdout(stdout).stderr(stderr).status() {
        Ok(status) => match status.code() {
            Some(code) => {
                println!("{}", u32::from_ne_bytes(code.to_ne_bytes()));
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("exit-code: 終了コードが無い ({status})");
                ExitCode::from(2)
            }
        },
        Err(error) => {
            eprintln!("exit-code: 動かせない: {error}");
            ExitCode::from(2)
        }
    }
}

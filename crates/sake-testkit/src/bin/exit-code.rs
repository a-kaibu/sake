//! ゲストを動かし、終了コードを 32 ビットの符号なしの十進で標準出力へ書く。CI の Windows のジョブが使う
//! (bash の `$?` は下位 8 ビットしか持たず、処理されなかった例外の番号 STATUS_* を比べられない)。
//!
//! 使い方: `exit-code <ゲストの名前> <実行ファイル> <標準出力のファイル> <標準エラーのファイル>`。実行ファイルの
//! ディレクトリで、一覧 (guest/guests.toml) のゲストの引数と標準入力 (無ければ NUL) を渡して動かす。標準入力はこのコマンドのものを
//! 継がせない: CI の段によって NUL とパイプのどちらにもなる。

use std::fs::File;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, ExitCode, ExitStatus, Stdio};

/// `command` を、標準入力のパイプへ `stdin` を書いて閉じるか、NUL を渡して、終わりまで動かす。
fn run(command: &mut Command, stdin: Option<&str>) -> std::io::Result<ExitStatus> {
    let Some(text) = stdin else { return command.stdin(Stdio::null()).status() };
    let mut child = command.stdin(Stdio::piped()).spawn()?;
    if let Some(mut pipe) = child.stdin.take() {
        pipe.write_all(text.as_bytes())?;
    }
    child.wait()
}

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [name, exe, stdout, stderr] = args.as_slice() else {
        eprintln!("使い方: exit-code <ゲストの名前> <実行ファイル> <標準出力のファイル> <標準エラーのファイル>");
        return ExitCode::from(2);
    };
    let Some(guest) = sake_testkit::GUESTS.iter().find(|guest| name.as_os_str() == guest.name) else {
        eprintln!("exit-code: guest/guests.toml に無いゲスト: {}", name.display());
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
    match run(command.args(guest.arguments).stdout(stdout).stderr(stderr), guest.stdin) {
        Ok(status) => if let Some(code) = status.code() {
            println!("{}", u32::from_ne_bytes(code.to_ne_bytes()));
            ExitCode::SUCCESS
        } else {
            eprintln!("exit-code: 終了コードが無い ({status})");
            ExitCode::from(2)
        },
        Err(error) => {
            eprintln!("exit-code: 動かせない: {error}");
            ExitCode::from(2)
        }
    }
}

//! sake のコマンド。
//!
//! `sake run <実行ファイル> [--root <ディレクトリ>] [--steps <上限>]`: 実行ファイルを、`--root`
//! (既定は実行ファイルのあるディレクトリ) を C:\ として実行し、ゲストの終了コードで終わる。
//! ゲストの終了以外の終わり方は標準エラーに書き、終了コード 125 で終わる。

use std::path::PathBuf;
use std::process::ExitCode;

use sake::end::End;
use sake::host::native::NativeHost;
use sake::run::{Options, run};

/// ゲストの終了以外で終わったときの終了コード。
const NOT_EXITED: u8 = 125;
/// 引数の誤り。
const USAGE: u8 = 2;

struct Args {
    exe: PathBuf,
    root: Option<PathBuf>,
    steps: Option<u64>,
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    match args.next().as_deref() {
        Some("run") => {}
        Some(other) => return Err(format!("知らないコマンド: {other}")),
        None => return Err("コマンドがありません".to_owned()),
    }
    let mut exe = None;
    let mut root = None;
    let mut steps = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => root = Some(PathBuf::from(args.next().ok_or("--root の値がありません")?)),
            "--steps" => {
                let value = args.next().ok_or("--steps の値がありません")?;
                steps = Some(value.parse::<u64>().map_err(|error| format!("--steps の値 {value}: {error}"))?);
            }
            _ if exe.is_none() => exe = Some(PathBuf::from(arg)),
            _ => return Err(format!("余分な引数: {arg}")),
        }
    }
    Ok(Args { exe: exe.ok_or("実行ファイルがありません")?, root, steps })
}

fn main() -> ExitCode {
    let args = match parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("sake: {message}\n使い方: sake run <実行ファイル> [--root <ディレクトリ>] [--steps <上限>]");
            return ExitCode::from(USAGE);
        }
    };
    let exe = match std::fs::read(&args.exe) {
        Ok(exe) => exe,
        Err(error) => {
            eprintln!("sake: {}: {error}", args.exe.display());
            return ExitCode::from(USAGE);
        }
    };
    let root = args.root.unwrap_or_else(|| args.exe.parent().map(PathBuf::from).unwrap_or_default());
    let mut host = NativeHost::new(root);
    let mut options = Options::default();
    if let Some(steps) = args.steps {
        options.step_limit = steps;
    }
    let outcome = run(&mut host, &exe, options);
    match outcome.end {
        End::Exited { code, exception } => {
            if let Some(exception) = exception {
                eprintln!("sake: 処理されなかった例外 {exception:x?}");
            }
            // ホストの終了コードは 8 ビットに切り詰められる。
            ExitCode::from(code.to_le_bytes()[0])
        }
        end @ (End::Unsupported(_)
        | End::BadImage(_)
        | End::Hung
        | End::StepLimit
        | End::Limit(_)
        | End::Host(_)
        | End::Broken(_)) => {
            eprintln!("sake: {end:?} ({} 命令)", outcome.steps);
            ExitCode::from(NOT_EXITED)
        }
    }
}

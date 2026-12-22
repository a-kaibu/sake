//! `sake linux`: 静的リンクの i386 と Arm64 の Linux の実行ファイルを、このプロセスの標準入出力で動かす ([`sake_linux::run`])。

use std::ffi::CString;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use sake::host::Clock as _;
use sake::run::Reference;
use sake_files::Reading;
use sake_files::store::InMemory;
use sake_host_native::NativeHost;
use sake_linux::abi::Abi;
use sake_linux::disk::Disk;
use sake_linux::elf::machine;
use sake_linux::end::End;
use sake_linux::machine::{Arm64, I386};
use sake_linux::run::{Options, Outcome, run};
use sake_linux::signals::number;
use sake_linux::stack::{Contents, Identity};

mod input;

use self::input::StandardInput;

/// 根のディレクトリの権限。木はこの実行だけのもので、使う人が持つ。
const ROOT_MODE: u16 = 0o755;

/// コマンドの名前。
pub(crate) const COMMAND: &str = "linux";

/// 動かすもの。
#[derive(Debug, PartialEq, Eq)]
struct Invocation {
    exe: String,
    /// 先頭は実行ファイルの名前。
    arguments: Vec<CString>,
    environment: Vec<CString>,
    steps: Option<u64>,
}

/// 選択肢は実行ファイルの前だけで読み、実行ファイルの後ろは全てゲストの引数。
///
/// # 契約
/// - 拒む: 実行ファイルが無い、値の無い選択肢、読めない値、知らない選択肢、途中に 0 のある文字列なら、その理由
/// - 後: 実行ファイル、ゲストの引数 (先頭は実行ファイルの名前)、`--env` の順の環境、命令の数の上限
/// - 失敗: 何も変えない
fn parse(mut args: impl Iterator<Item = String>) -> Result<Invocation, String> {
    let owned = |text: String| CString::new(text).map_err(|error| format!("途中に 0 のある文字列は渡せない: {error}"));
    let mut environment = Vec::new();
    let mut steps = None;
    let exe = loop {
        let arg = args.next().ok_or("実行ファイルがありません")?;
        match arg.as_str() {
            "--env" => {
                let value = args.next().filter(|value| value.contains('=')).ok_or("--env の値 <名前>=<値> がありません")?;
                environment.push(owned(value)?);
            }
            "--steps" => {
                let value = args.next().ok_or("--steps の値がありません")?;
                steps = Some(value.parse::<u64>().map_err(|error| format!("--steps の値 {value}: {error}"))?);
            }
            option if option.starts_with("--") => return Err(format!("知らない選択肢: {option}")),
            _ => break arg,
        }
    };
    let arguments = std::iter::once(exe.clone()).chain(args).map(owned).collect::<Result<_, _>>()?;
    Ok(Invocation { exe, arguments, environment, steps })
}

/// 終わり方を、シェルと同じ終了コードにする。
///
/// # 契約
/// - 後: 終了したなら終了コード、シグナルなら 128 と番号の和、そうでなければ終わり方を標準エラーへ書いて NOT_EXITED
fn finish(outcome: &Outcome) -> ExitCode {
    match &outcome.end {
        End::Exited(code) => ExitCode::from(*code),
        End::Signaled(signal) => {
            eprintln!("sake: {signal:?}");
            ExitCode::from(number(*signal).saturating_add(128))
        }
        end @ (End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_)) => {
            eprintln!("sake: {end:?} ({} 命令)", outcome.steps);
            ExitCode::from(crate::NOT_EXITED)
        }
    }
}

/// 残りの引数 `args` の実行ファイルを、終わるまで動かす。
///
/// # 契約
/// - 後: 引数を読めなければ使い方を標準エラーへ書いて使い方の誤り。読めれば実行した終わり方の終了コード。標準出力と標準エラーへ書くのはゲスト
pub(crate) fn main(args: impl Iterator<Item = String>) -> ExitCode {
    let invocation = match parse(args) {
        Ok(invocation) => invocation,
        Err(message) => {
            eprintln!("sake: {message}\n{}", crate::HELP);
            return ExitCode::from(crate::USAGE);
        }
    };
    let path = PathBuf::from(&invocation.exe);
    let exe = match crate::read(&path) {
        Ok(exe) => exe,
        Err(code) => return code,
    };
    let mut host = NativeHost::new(PathBuf::new());
    let process = std::process::id();
    let Some(name) = invocation.arguments.first() else { return ExitCode::from(crate::USAGE) };
    let arguments: Vec<_> = invocation.arguments.iter().map(CString::as_c_str).collect();
    let environment: Vec<_> = invocation.environment.iter().map(CString::as_c_str).collect();
    let identity = Identity { user: 1000, group: 1000, process, parent: 1 };
    let contents = Contents { path: name, arguments: &arguments, environment: &environment, identity };
    let mut options = Options::default();
    if let Some(steps) = invocation.steps {
        options.step_limit = steps;
    }
    let mut disk = match Disk::new(identity, ROOT_MODE, Reading::Relative, InMemory::new(crate::FILES_MAX), host.wall()) {
        Ok(disk) => disk,
        Err(failure) => {
            eprintln!("sake: ファイルの木を作れない: {failure:?}");
            return ExitCode::from(crate::NOT_EXITED);
        }
    };
    let mut input = StandardInput::new(io::stdin());
    finish(&match machine(&exe) {
        Some(Abi::Arm64) => run(&mut host, &mut input, &mut disk, Arm64::default(), &exe, contents, options),
        Some(Abi::I386) | None => run(&mut host, &mut input, &mut disk, I386::new(&mut Reference), &exe, contents, options),
    })
}

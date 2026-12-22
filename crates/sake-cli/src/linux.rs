//! `sake linux`: 静的リンクの i386 の Linux の実行ファイルを、このプロセスの標準入出力で動かす ([`sake_linux::run`])。

use std::ffi::CString;
use std::io::{self, BufRead as _};
use std::path::PathBuf;
use std::process::ExitCode;

use sake::host::{Clock as _, StorageError};
use sake::run::Reference;
use sake_host_native::NativeHost;
use sake_linux::end::{End, Signal};
use sake_linux::input::Input;
use sake_linux::run::{Options, Outcome, run};
use sake_linux::stack::{Contents, Identity};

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

/// プロセスの標準入力。
struct StandardInput(io::StdinLock<'static>);

impl Input for StandardInput {
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (届いた分を渡すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<&[u8], StorageError>)]
    fn arrived(&mut self) -> Result<&[u8], StorageError> {
        self.0.fill_buf().map_err(|_| StorageError::Failed)
    }

    ///
    /// 篩型で絞らない: 長さの上限は届いた分で決まり、型の上では見えない
    #[flux_rs::spec(fn(&mut Self, usize))]
    fn consume(&mut self, count: usize) {
        self.0.consume(count);
    }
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
            ExitCode::from(match signal {
                Signal::IllegalInstruction => 132,
                Signal::Trap => 133,
                Signal::FloatingPoint => 136,
                Signal::Segmentation => 139,
            })
        }
        end @ (End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::StepLimit | End::Halted | End::Limit(_) | End::Host(_) | End::Broken(_)) => {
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
    // AT_RANDOM は実行ごとに違う値であればよい (ゲストがスタックの検査の値などに使う)。
    let [a, b, c, d, e, f, g, h] = host.wall().utc.to_le_bytes();
    let [i, j, k, l] = process.to_le_bytes();
    let random = [a, b, c, d, e, f, g, h, i, j, k, l, a, b, c, d];
    let Some(name) = invocation.arguments.first() else { return ExitCode::from(crate::USAGE) };
    let arguments: Vec<_> = invocation.arguments.iter().map(CString::as_c_str).collect();
    let environment: Vec<_> = invocation.environment.iter().map(CString::as_c_str).collect();
    let identity = Identity { user: 1000, group: 1000, process, parent: 1 };
    let contents = Contents { path: name, arguments: &arguments, environment: &environment, identity, random };
    let mut options = Options::default();
    if let Some(steps) = invocation.steps {
        options.step_limit = steps;
    }
    finish(&run(&mut host, &mut StandardInput(io::stdin().lock()), &mut Reference, &exe, contents, options))
}

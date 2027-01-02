//! `sake mac`: Mac のコマンド (静的リンクの x86-64 の Mach-O) を実行する。
//!
//! プログラムは空のディレクトリ `/Users/sake` から始まる。ホストのファイルは `--mount` で写した物だけが見え、ゲストの書いたものは
//! メモリの中だけにある (ホストは変わらない)。環境変数は渡さない。

use std::io;
use std::path::Path;
use std::process::ExitCode;

use sake_files::{Files, Hosted, Stamp};
use sake_files::store::InMemory;
use sake_host_native::NativeHost;
use sake_mac::Remembering;
use sake_mac::end::End;
use sake_mac::home;
use sake_mac::run::{self, Options, Program, Progress};
use sake_mac::stack::Contents;

use crate::input::StandardInput;
use crate::mount::Mount;
use crate::net::{source_address, Alias, Guest, Network, operating_system};
use crate::{NOT_EXITED, USAGE, read};

/// 使い方。
pub(crate) const HELP: &str = "  sake mac [--steps <上限>] [--mount <ゲストの名前>=<ホストの名前>]… <Mac の実行ファイル> [引数…]";

/// 終わり方を、このコマンドの終了コードにする。
///
/// # 契約
/// - 後: 終了したならその終了コード、シグナルなら shell と同じ 128 + 番号、他は終わり方を標準エラーへ書いて NOT_EXITED @test(a_mac_command_runs_with_its_arguments)
fn finish(end: End, steps: u64) -> ExitCode {
    match end {
        End::Exited(code) => ExitCode::from(code),
        End::Signaled(signal) => {
            eprintln!("sake: シグナル {signal:?}");
            ExitCode::from(signal.number().saturating_add(128))
        }
        End::Refused(_) | End::ArgumentsTooLong | End::Unsupported(_) | End::Aborted(_) | End::Host(_) => {
            eprintln!("sake: {end:?} ({steps} 命令)");
            ExitCode::from(NOT_EXITED)
        }
    }
}

/// ゲストの始めのファイルの層に、`mounts` の物を写したもの。
pub(crate) fn files(mounts: &[Mount]) -> Result<Files<InMemory>, ExitCode> {
    let mut files = home::files().map_err(|failure| {
        eprintln!("sake: 標準の記述子: {failure:?}");
        ExitCode::from(NOT_EXITED)
    })?;
    mount(&mut files, mounts)?;
    Ok(files)
}

/// ゲストの `files` に `mounts` の物を写す。
pub(crate) fn mount(files: &mut Files<InMemory>, mounts: &[Mount]) -> Result<(), ExitCode> {
    Mount::put_all(mounts, |path, what| home::put(files, path, what)).map_err(|message| {
        eprintln!("sake: {message}");
        ExitCode::from(NOT_EXITED)
    })
}

/// ゲストの根からの名前 `path` に、ディレクトリを置く。
pub(crate) fn folder(files: &mut Files<InMemory>, path: &str) -> Result<(), ExitCode> {
    home::put(files, path.as_bytes(), Hosted::Folder(Stamp::Now)).map_err(|failure| {
        eprintln!("sake: {path} を置けない: {failure:?}");
        ExitCode::from(NOT_EXITED)
    })
}

/// `args` は `sake mac` の後ろの引数。
///
/// # 契約
/// - 拒む: 実行ファイルが無いか、読めないか、上限が読めなければ、理由を標準エラーへ書き、使い方の誤りの終了コード @test(a_mac_command_runs_with_its_arguments)
/// - 後: 残りの引数を渡して実行した終わり方の終了コード @test(a_mac_command_runs_with_its_arguments)
/// - 後: `--mount` のホストの物は、ゲストの名前で読める @test(sake-cli::cli a_mac_command_reads_what_was_mounted)
pub(crate) fn main(args: &[String]) -> Result<ExitCode, ExitCode> {
    let usage = |message: &str| {
        eprintln!("sake: {message}\n使い方:\n{HELP}");
        ExitCode::from(USAGE)
    };
    let mut options = Options::default();
    let mut words = args;
    let mut mounts = Vec::new();
    loop {
        let value = |name: &str| words.get(1).ok_or_else(|| usage(&format!("{name} の値がありません")));
        match words.first().map(String::as_str) {
            Some("--steps") => {
                let limit = value("--steps")?;
                options.step_limit = limit.parse::<u64>().map_err(|error| usage(&format!("--steps の値 {limit}: {error}")))?;
            }
            Some("--mount") => mounts.push(Mount::parse(value("--mount")?).map_err(|message| usage(&message))?),
            Some(_) | None => break,
        }
        words = words.get(2..).unwrap_or_default();
    }
    let Some(path) = words.first() else { return Err(usage("実行ファイルがありません")) };
    let exe = read(Path::new(path))?;
    let mut arguments: Vec<&[u8]> = Vec::new();
    for word in words {
        arguments.push(word.as_bytes());
    }
    let contents = Contents { path: path.as_bytes(), arguments: &arguments, environment: &[] };
    let mut files = files(&mounts)?;
    let mut host = NativeHost::new(std::path::PathBuf::new());
    // 外への接続は、このプロセスのソケットで運ぶ。
    files.wire().open(source_address());
    let mut network = Network::new(operating_system, Alias::default());
    let outcome = run::run_between(&mut host, &mut StandardInput::new(io::stdin()), &mut Remembering::default(), &mut files, Program { exe: &exe, contents }, options, |input, files, progress| {
        let guest = match progress {
            Progress::Ran => Guest::Ran,
            Progress::Waiting => Guest::Waiting,
            Progress::Over(_) => {
                files.close_all().map_err(End::from)?;
                Guest::Over
            }
        };
        network.turn(input, &mut files.wire(), guest).map_err(End::from)
    });
    Ok(finish(outcome.end, outcome.steps))
}

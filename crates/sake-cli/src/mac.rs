//! `sake mac`: Mac のコマンド (静的リンクの x86-64 の Mach-O) を実行する。
//!
//! プログラムは空のディレクトリから始まり、作ったファイルはメモリの中だけにある (ホストのファイルは見えない)。環境変数は渡さない。

use std::path::Path;
use std::process::ExitCode;

use sake_files::store::InMemory;
use sake_files::{Access, Files, Identity, Rules, Start};
use sake_guestmem::region::VecRegion;
use sake_host_native::NativeHost;
use sake_mac::calls::{ERROR, INPUT, OUTPUT};
use sake_mac::end::End;
use sake_mac::run::{self, Options};
use sake_mac::stack::Contents;

use crate::{NOT_EXITED, USAGE, read};

/// 使い方。
pub(crate) const HELP: &str = "  sake mac [--steps <上限>] <Mac の実行ファイル> [引数…]";

/// メモリの中のファイルの大きさの上限 (バイト)。
const FILES_MAX: usize = 1 << 30;

/// 始めの利用者とディレクトリ。macOS の最初の利用者 (501、グループ 20) と、その利用者だけのディレクトリ。
const HOME: Start = Start { identity: Identity { user: 501, group: 20 }, root: Identity { user: 501, group: 20 }, mode: 0o700, mask: 0o022, descriptors: 256 };

/// 標準入力・標準出力・標準エラー出力だけが開いた、空のファイルの層。
///
/// # 契約
/// - 拒む: 標準の記述子を開けなければ理由を標準エラーへ書き、使い方の誤りの終了コード
/// - 後: 記述子 0 は読むだけ、1 と 2 は書くだけで開いている @test(a_mac_command_runs_with_its_arguments)
fn files() -> Result<Files<InMemory>, ExitCode> {
    let mut files = Files::new(Rules::MACOS, HOME, InMemory::new(FILES_MAX));
    for (fd, outside, access) in [(0, INPUT, Access::Read), (1, OUTPUT, Access::Write), (2, ERROR, Access::Write)] {
        files.attach(fd, outside, access).map_err(|failure| {
            eprintln!("sake: 標準の記述子 {fd}: {failure:?}");
            ExitCode::from(USAGE)
        })?;
    }
    Ok(files)
}

/// 終わり方を、このコマンドの終了コードにする。
///
/// # 契約
/// - 後: 終了したならその終了コード、シグナルなら shell と同じ 128 + 番号、他は終わり方を標準エラーへ書いて NOT_EXITED @test(a_mac_command_runs_with_its_arguments)
///
/// 篩型で絞らない: 命令の数はどの値でも (書くだけ)
#[flux_rs::spec(fn(End, u64) -> ExitCode)]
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

/// `args` は `sake mac` の後ろの引数。
///
/// # 契約
/// - 拒む: 実行ファイルが無いか、読めないか、上限が読めなければ、理由を標準エラーへ書き、使い方の誤りの終了コード @test(a_mac_command_runs_with_its_arguments)
/// - 後: 残りの引数を渡して実行した終わり方の終了コード @test(a_mac_command_runs_with_its_arguments)
///
/// 篩型で絞らない: 引数はどの並びでも (使えなければ拒む)
#[flux_rs::spec(fn(&[String]) -> Result<ExitCode, ExitCode>)]
pub(crate) fn main(args: &[String]) -> Result<ExitCode, ExitCode> {
    let usage = |message: &str| {
        eprintln!("sake: {message}\n使い方:\n{HELP}");
        ExitCode::from(USAGE)
    };
    let mut options = Options::default();
    let mut words = args;
    if args.first().is_some_and(|word| word == "--steps") {
        let limit = args.get(1).ok_or_else(|| usage("--steps の値がありません"))?;
        options.step_limit = limit.parse::<u64>().map_err(|error| usage(&format!("--steps の値 {limit}: {error}")))?;
        words = args.get(2..).unwrap_or_default();
    }
    let Some(path) = words.first() else { return Err(usage("実行ファイルがありません")) };
    let exe = read(Path::new(path))?;
    let mut arguments: Vec<&[u8]> = Vec::new();
    for word in words {
        arguments.push(word.as_bytes());
    }
    let contents = Contents { path: path.as_bytes(), arguments: &arguments, environment: &[] };
    let mut host = NativeHost::new(std::path::PathBuf::new());
    let outcome = run::run(&mut host, VecRegion::default(), &mut files()?, &exe, contents, options);
    Ok(finish(outcome.end, outcome.steps))
}

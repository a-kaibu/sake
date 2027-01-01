//! `sake linux`: i386 と Arm64 の Linux の実行ファイルを、このプロセスの標準入出力で動かす ([`sake_linux::run`])。

use std::ffi::CString;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use sake::host::Clock as _;
use sake::run::{Cached, Reference};
use sake_host_native::NativeHost;
use sake_linux::abi::Abi;
use sake_linux::disk::{Executable, home};
use sake_linux::elf::machine;
use sake_linux::end::End;
use sake_linux::machine::{Arm64, I386, X64};
use sake_linux::run::{Progress, Options, Outcome, run_between};
use sake_linux::stack::{Contents, Identity};


use crate::input::StandardInput;
use crate::mount::Mount;
use crate::net::{Alias, Guest, Network, operating_system, resolver, source_address};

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
    mounts: Vec<Mount>,
}

/// 選択肢は実行ファイルの前だけで読み、実行ファイルの後ろは全てゲストの引数。
fn parse(mut args: impl Iterator<Item = String>) -> Result<Invocation, String> {
    let owned = |text: String| CString::new(text).map_err(|error| format!("途中に 0 のある文字列は渡せない: {error}"));
    let mut environment = Vec::new();
    let mut steps = None;
    let mut mounts = Vec::new();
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
            "--mount" => mounts.push(Mount::parse(&args.next().ok_or("--mount の値がありません")?)?),
            option if option.starts_with("--") => return Err(format!("知らない選択肢: {option}")),
            _ => break arg,
        }
    };
    let arguments = std::iter::once(exe.clone()).chain(args).map(owned).collect::<Result<_, _>>()?;
    Ok(Invocation { exe, arguments, environment, steps, mounts })
}

/// 終わり方を、シェルと同じ終了コードにする。
fn finish(outcome: &Outcome) -> ExitCode {
    match &outcome.end {
        End::Exited(code) => ExitCode::from(*code),
        End::Signaled(signal) => {
            eprintln!("sake: {signal:?}");
            ExitCode::from(signal.number().saturating_add(128))
        }
        end @ (End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_)) => {
            eprintln!("sake: {end:?} ({} 命令)", outcome.steps);
            ExitCode::from(crate::NOT_EXITED)
        }
    }
}

/// 残りの引数 `args` の実行ファイルを、終わるまで動かす。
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
    let identity = Identity { user: 1000, group: 1000, process, parent: 1, process_group: 1, session: 1 };
    let contents = Contents { path: name, arguments: &arguments, environment: &environment, identity };
    let mut options = Options::default();
    if let Some(steps) = invocation.steps {
        options.step_limit = steps;
    }
    let mut disk = match home(identity, host.wall(), Executable { name, contents: &exe }) {
        Ok(disk) => disk,
        Err(failure) => {
            eprintln!("sake: ファイルの木を作れない: {failure:?}");
            return ExitCode::from(crate::NOT_EXITED);
        }
    };
    for mount in &invocation.mounts {
        if let Err(message) = mount.put(|path, what| disk.host_put(path, what)) {
            eprintln!("sake: {message}");
            return ExitCode::from(crate::NOT_EXITED);
        }
    }
    let mut input = StandardInput::new(io::stdin());
    // 外への接続は、このプロセスのソケットで運ぶ。
    disk.wire().open(source_address());
    // (設定が読めないホストでは、ゲストも名前解決の設定を持たない)
    let (resolution, alias) = match std::fs::read_to_string("/etc/resolv.conf") {
        Ok(host) => resolver(&host),
        Err(error) if error.kind() == io::ErrorKind::NotFound => (String::new(), Alias::default()),
        Err(error) => {
            eprintln!("sake: /etc/resolv.conf を読めない: {error}");
            return ExitCode::from(crate::NOT_EXITED);
        }
    };
    if let Err(failure) = disk.resolve_with(resolution.as_bytes()) {
        eprintln!("sake: /etc/resolv.conf を置けない: {failure:?}");
        return ExitCode::from(crate::NOT_EXITED);
    }
    options.yields = true;
    let mut network = Network::new(operating_system, alias);
    finish(&match machine(&exe) {
        Some(Abi::Arm64) => run_between(&mut host, &mut input, &mut disk, Arm64::new(&mut Reference), contents, options, |_, input, disk, progress| network.turn(input, &mut disk.wire(), guest(progress))),
        Some(Abi::X64) => run_between(&mut host, &mut input, &mut disk, X64::new(&mut Reference), contents, options, |_, input, disk, progress| network.turn(input, &mut disk.wire(), guest(progress))),
        Some(Abi::I386) | None => run_between(&mut host, &mut input, &mut disk, I386::new(&mut Cached::default()), contents, options, |_, input, disk, progress| network.turn(input, &mut disk.wire(), guest(progress))),
    })
}

/// 外との通信を運ぶ側に伝える進み具合。
const fn guest(progress: &Progress) -> Guest {
    match progress {
        // (時刻まで待つのは `run_between` がする)
        Progress::Ran | Progress::Dozing(_) => Guest::Ran,
        Progress::Waiting => Guest::Waiting,
        Progress::Over(_) => Guest::Over,
    }
}

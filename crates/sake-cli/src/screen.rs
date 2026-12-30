//! X11 (Linux) と Mac の GUI アプリを、画面の木で操作する `agent`。

use std::path::PathBuf;
use std::process::ExitCode;

use sake_host_native::NativeHost;

use crate::args::Exe;
use crate::mount::Mount;
use crate::program::read;
use crate::{NOT_EXITED, USAGE, agent};

/// X11 を使う Linux の実行ファイルを、画面を読んで動かす。
pub(crate) fn linux(exe: &Exe, mounts: &[Mount]) -> Result<ExitCode, ExitCode> {
    let contents = read(&exe.path)?;
    use sake::host::Clock as _;
    let mut host = NativeHost::new(PathBuf::new()).with_virtual_clock().with_output_on_stderr();
    let failed = |message: String| {
        eprintln!("sake: {message}");
        ExitCode::from(NOT_EXITED)
    };
    let words = agent::linux::command_line(&exe.path, &exe.arguments).map_err(failed)?;
    let mut disk = agent::linux::disk(host.wall(), &words, &contents, mounts).map_err(failed)?;
    let started = agent::linux::start(&mut host, &mut disk, &words, agent::linux::options()).map_err(failed)?;
    match agent::serve(started, std::io::stdin().lock(), std::io::stdout().lock()) {
        Ok(None) => Ok(ExitCode::SUCCESS),
        Ok(Some(ended)) => Ok(ended.code()),
        Err(error) => {
            eprintln!("sake: {error}");
            Err(ExitCode::from(USAGE))
        }
    }
}

/// Mac の実行ファイルの `agent`。
pub(crate) fn mac(exe: &Exe) -> Result<ExitCode, ExitCode> {
    let contents = read(&exe.path)?;
    let host = NativeHost::new(PathBuf::new()).with_virtual_clock().with_output_on_stderr();
    let path = exe.path.to_string_lossy();
    let mut arguments: Vec<&[u8]> = vec![path.as_bytes()];
    arguments.extend(exe.arguments.iter().map(String::as_bytes));
    let files = sake_mac::home::files().map_err(|failure| {
        eprintln!("sake: 標準の記述子: {failure:?}");
        ExitCode::from(USAGE)
    })?;
    let program = sake_mac::run::Program { exe: &contents, contents: sake_mac::stack::Contents { path: path.as_bytes(), arguments: &arguments, environment: &[] } };
    let started = agent::mac::start(host, files, program, sake_mac::run::Options::default());
    match agent::serve(started, std::io::stdin().lock(), std::io::stdout().lock()) {
        Ok(None) => Ok(ExitCode::SUCCESS),
        Ok(Some(ended)) => Ok(agent::mac::code(*ended)),
        Err(error) => {
            eprintln!("sake: {error}");
            Err(ExitCode::from(USAGE))
        }
    }
}

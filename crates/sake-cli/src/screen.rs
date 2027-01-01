//! X11 (Linux) と Mac の GUI アプリを、画面の木で操作する `agent`。

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sake_host_native::NativeHost;
use sake_mac_core::appkit::bundle;
use sake_mac_core::plist;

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

/// `.app` の束を置くゲストのディレクトリ。
const APPLICATIONS: &str = "/Applications";

/// 始める Mac のプログラム。
struct Launched {
    contents: Vec<u8>,
    /// ゲストから見た実行ファイルの道。
    path: String,
    /// 束なら、ゲストに写す指定。
    bundle: Option<Mount>,
}

/// `path` の実行ファイルか `.app` の束。束は `/Applications` に写し、`Info.plist` の実行ファイルを始める。
fn launched(path: &Path) -> Result<Launched, ExitCode> {
    if !agent::mac::is_bundle(path) {
        return Ok(Launched { contents: read(path)?, path: path.to_string_lossy().into_owned(), bundle: None });
    }
    let failed = |message: String| {
        eprintln!("sake: {}: {message}", path.display());
        ExitCode::from(NOT_EXITED)
    };
    let whole = std::fs::canonicalize(path).map_err(|error| failed(error.to_string()))?;
    let name = whole.file_name().and_then(|name| name.to_str()).ok_or_else(|| failed("束の名前が UTF-8 でない".to_owned()))?;
    let list = read(&whole.join("Contents/Info.plist"))?;
    let list = plist::parse(&list).map_err(|broken| failed(format!("Info.plist を読めない: {broken:?}")))?;
    let executable = bundle::executable(&list).ok_or_else(|| failed("Info.plist に CFBundleExecutable の名前が無い".to_owned()))?;
    let contents = read(&whole.join("Contents/MacOS").join(executable))?;
    let guest = format!("{APPLICATIONS}/{name}");
    Ok(Launched { contents, path: format!("{guest}/Contents/MacOS/{executable}"), bundle: Some(Mount::at(guest, whole)) })
}

/// Mac の実行ファイルと `.app` の束の `agent`。
pub(crate) fn mac(exe: &Exe, mounts: &[Mount]) -> Result<ExitCode, ExitCode> {
    let Launched { contents, path, bundle } = launched(&exe.path)?;
    let host = NativeHost::new(PathBuf::new()).with_virtual_clock().with_output_on_stderr();
    let mut arguments: Vec<&[u8]> = vec![path.as_bytes()];
    arguments.extend(exe.arguments.iter().map(String::as_bytes));
    let mut files = crate::mac::files(mounts)?;
    if let Some(bundle) = &bundle {
        crate::mac::folder(&mut files, APPLICATIONS)?;
        crate::mac::mount(&mut files, bundle)?;
    }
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

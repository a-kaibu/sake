//! 実行するもの (実行ファイル・DLL・フォント・標準入力・引数) と、記録・互換設定のファイルの読み書き。

use std::path::Path;
use std::process::ExitCode;

use sake::compat::{NotTarget, Profile};
use sake::run::{Arguments, Options, Program, Stdin, join_arguments};
use sake_host_native::{read_fonts, read_program};
use sake_trace as trace;
use sake_trace::{ReplayError, text};

use crate::USAGE;
use crate::args::Exe;

/// ファイルの中身。
pub(crate) fn read(path: &Path) -> Result<Vec<u8>, ExitCode> {
    std::fs::read(path).map_err(|error| {
        eprintln!("sake: {}: {error}", path.display());
        ExitCode::from(USAGE)
    })
}

/// 読んだ記録。
pub(crate) fn read_trace(path: &Path) -> Result<trace::Trace, ExitCode> {
    let bytes = read(path)?;
    let parsed = String::from_utf8(bytes).map_err(|_| ReplayError::Format { line: 0, reason: "UTF-8 でない" }).and_then(|text| text::parse(&text));
    parsed.map_err(|error| {
        eprintln!("sake: {}: {error:?}", path.display());
        ExitCode::from(USAGE)
    })
}

/// ファイルの中身を `contents` にする。
pub(crate) fn write(path: &Path, contents: &str) -> Result<(), ExitCode> {
    std::fs::write(path, contents).map_err(|error| {
        eprintln!("sake: {}: {error}", path.display());
        ExitCode::from(USAGE)
    })
}

/// 互換設定を読んで実行の設定へ当てる。
pub(crate) fn with_compat(path: &Path, image: &[u8], options: Options) -> Result<Options, ExitCode> {
    let bytes = read(path)?;
    let fail = |message: String| {
        eprintln!("sake: {}: {message}", path.display());
        ExitCode::from(USAGE)
    };
    let text = String::from_utf8(bytes).map_err(|_| fail("UTF-8 でない".to_owned()))?;
    let profile = Profile::parse(&text).map_err(|error| fail(format!("{} 行目: {}", error.line, error.reason)))?;
    profile.apply(image, options).map_err(|NotTarget| fail("実行ファイルが互換設定の対象 (sha256) と違う".to_owned()))
}

/// 標準入力の中身を、ファイルか、`-` ならこのコマンドの標準入力の終わりまで読む。
pub(crate) fn read_stdin(path: &Path) -> Result<Vec<u8>, ExitCode> {
    if path != Path::new("-") {
        return read(path);
    }
    let mut bytes = Vec::new();
    let read = std::io::Read::read_to_end(&mut std::io::stdin().lock(), &mut bytes);
    match read {
        Ok(_) => Ok(bytes),
        Err(error) => {
            eprintln!("sake: 標準入力: {error}");
            Err(ExitCode::from(USAGE))
        }
    }
}

/// 実行ファイル `exe` と同じディレクトリの DLL (と `--fonts` の機械のフォント、`--stdin` の標準入力、`--` の後の引数) を読み、実行するもの ([`Program`]) として `use_it` へ渡す。
pub(crate) fn with_program<R>(exe: &Exe, use_it: impl FnOnce(Program<'_>) -> Result<R, ExitCode>) -> Result<R, ExitCode> {
    let usage = |message: String| {
        eprintln!("sake: {message}");
        ExitCode::from(USAGE)
    };
    let mut files = read_program(&exe.path).map_err(usage)?;
    if let Some(dir) = &exe.fonts {
        files.fonts = read_fonts(dir).map_err(usage)?;
    }
    let stdin = exe.stdin.as_deref().map(read_stdin).transpose()?;
    let line = join_arguments(&exe.arguments);
    let arguments = Arguments::new(&line).ok_or_else(|| usage("引数に制御文字がある".to_owned()))?;
    let stdin = stdin.as_deref().map_or(Stdin::Nul, Stdin::Pipe);
    files.with(|program| use_it(program.listing(exe.font_list).with_arguments(arguments).with_stdin(stdin))).map_err(usage)?
}

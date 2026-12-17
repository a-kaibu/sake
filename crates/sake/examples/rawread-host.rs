//! Rawread の Windows 照合が使う実ホスト。製品のコマンドに試験のための引数を足さない。

use std::fs::File;
use std::io::Read;
use std::process::ExitCode;

use sake::end::End;
use sake::host::native::NativeHost;
use sake::run::{Arguments, Options, Program, Reference, run_program};
use sake_testkit::{RAWREAD, RAWREAD_EXIT};

fn run() -> Option<End> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let [mode, exe] = arguments.as_slice() else { return None };
    let mode = mode.to_str()?;
    if !matches!(mode, "b" | "t" | "w" | "c") {
        return None;
    }
    let mut image = Vec::new();
    File::open(exe).ok()?.take(8192).read_to_end(&mut image).ok()?;
    if image.as_slice() != RAWREAD {
        return None;
    }
    let mut host = NativeHost::new(std::env::current_dir().ok()?);
    let program = Program::exe(RAWREAD).with_arguments(Arguments::new(mode)?);
    let options = Options { step_limit: 1_000_000, ..Options::default() };
    Some(run_program(&mut host, &mut Reference, program, options).end)
}

fn main() -> ExitCode {
    match run() {
        Some(End::Exited { code: RAWREAD_EXIT, exception: None }) => ExitCode::from(42),
        Some(_) => ExitCode::from(125),
        None => ExitCode::from(2),
    }
}

//! パイプの段: 一つのコマンドを、止まるまで少しずつ進める。

mod gui;
mod linux;
mod mac;
mod source;
mod windows;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;

use sake::run::{Cached, Reference};
use sake_guestmem::region::VecRegion;
use sake_host_native::{NativeHost, Pipe};
use sake_linux::Spaces;
use sake_linux::elf::machine;
use sake_linux::machine::{Arm64, I386, X64};
use sake_mac::Remembering;
use sake_mac::input::{Input, Span};
use sake_files::store::InMemory;

use self::gui::gui;
use self::linux::{Linux, linux};
use self::mac::{Mac, mac};
pub(super) use self::source::{Source, Taken};
use self::windows::{Windows, windows};
use super::gui::Gui;
use crate::input::StandardInput;
use crate::{NOT_EXITED, USAGE, read};

/// Linux と Mac の段が分け合う、一つのカーネルのアドレス空間 (どちらの段も無ければ作らない)。
#[derive(Default)]
pub(super) struct Shared {
    spaces: Option<Spaces<VecRegion>>,
}

impl Shared {
    /// 分け合うアドレス空間。`os` の段を読み込んだ後は、ある。
    fn spaces(&mut self, os: &str) -> Result<&mut Spaces<VecRegion>, ExitCode> {
        let Some(spaces) = &mut self.spaces else { return Err(failed(os, &"カーネルが無い")) };
        Ok(spaces)
    }
}

/// 一つの段の実行器。段の OS が決まるのは読み込むときなので、どちらの分も持つ。
#[derive(Default)]
pub(super) struct Executor {
    i386: Cached,
    linux: Reference,
    mac: Remembering,
}

/// 段ごとの実行器。
pub(super) type Executors = Vec<Executor>;

/// 段を一度進めた結果。
pub(super) enum Step {
    /// まだ進められる。
    Ran,
    /// 入力が届くまで進めない。
    Starved,
    /// この時間が過ぎるまで進めない。
    Sleeping(Span),
    /// 終わった。値はシェルと同じ終了コード。
    Over(u8),
}

/// パイプの一つの段。
pub(super) enum Stage<'r> {
    Linux(Box<Linux<I386<'r, Cached>>>),
    LinuxArm64(Box<Linux<Arm64<'r, Reference>>>),
    LinuxX64(Box<Linux<X64<'r, Reference>>>),
    Mac(Box<Mac<'r>>),
    Windows(Windows),
    GuiLinux(Box<Gui<crate::agent::linux::Running<'static, NativeHost, InMemory>>>),
    GuiMac(Box<Gui<crate::agent::mac::Running<NativeHost>>>),
    GuiWindows(Box<Gui<crate::agent::windows::Running>>),
}

impl Stage<'_> {
    /// 次に止まる所まで進める。
    pub(super) fn step(&mut self, shared: &mut Shared, input: &mut Source<'_>) -> Result<Step, ExitCode> {
        match self {
            Stage::Linux(stage) => stage.step(shared, input),
            Stage::LinuxArm64(stage) => stage.step(shared, input),
            Stage::LinuxX64(stage) => stage.step(shared, input),
            Stage::Mac(stage) => stage.step(shared, input),
            Stage::Windows(stage) => stage.step(input),
            Stage::GuiLinux(stage) => stage.step(input),
            Stage::GuiMac(stage) => stage.step(input),
            Stage::GuiWindows(stage) => stage.step(input),
        }
    }
}

/// 全ての段が進めないときに、`sleeping` の時間か、`outer` が真なら外の標準入力が届くまで待つ。
pub(super) fn wait(input: &mut StandardInput, sleeping: Option<Span>, outer: bool) -> Result<(), String> {
    match (sleeping, outer) {
        (None, false) => Err("パイプのどの段も進めない".to_owned()),
        (Some(time), false) => {
            crate::input::sleep(time);
            Ok(())
        }
        (limit, true) => input.wait(limit).map(|_| ()).map_err(|error| format!("標準入力: {error:?}")),
    }
}

fn failed(what: &str, why: &dyn std::fmt::Debug) -> ExitCode {
    eprintln!("sake: {what}: {why:?}");
    ExitCode::from(NOT_EXITED)
}

/// `command` (実行ファイルと引数) の段を作る。実行ファイルの形で、Linux (ELF)・Mac (Mach-O)・Windows (他) を選ぶ。
/// 標準出力は、`output` があればそのパイプへ、無ければこのコマンドの標準出力へ書く。
pub(super) fn load<'r>(shared: &mut Shared, command: &[String], output: Option<Rc<RefCell<Pipe>>>, executor: &'r mut Executor) -> Result<Stage<'r>, ExitCode> {
    let Some((path, arguments)) = command.split_first() else { return Err(ExitCode::from(USAGE)) };
    if path == "gui" {
        return gui(arguments, output);
    }
    let exe = read(Path::new(path))?;
    let host = |root: PathBuf| match &output {
        Some(pipe) => NativeHost::new(root).with_output_to(pipe.clone()),
        None => NativeHost::new(root),
    };
    if let Some(abi) = machine(&exe) {
        let host = host(PathBuf::new());
        return match abi {
            sake_linux::abi::Abi::Arm64 => linux(shared, Arm64::new(&mut executor.linux), host, command, &exe).map(Box::new).map(Stage::LinuxArm64),
            sake_linux::abi::Abi::X64 => linux(shared, X64::new(&mut executor.linux), host, command, &exe).map(Box::new).map(Stage::LinuxX64),
            sake_linux::abi::Abi::I386 => linux(shared, I386::new(&mut executor.i386), host, command, &exe).map(Box::new).map(Stage::Linux),
        };
    }
    // Mach-O の 64 ビット (リトルエンディアン) と、複数の CPU をまとめた形。
    if exe.starts_with(&[0xCF, 0xFA, 0xED, 0xFE]) || exe.starts_with(&[0xCA, 0xFE, 0xBA, 0xBE]) {
        return mac(shared, &mut executor.mac, host(PathBuf::new()), command, &exe).map(Box::new).map(Stage::Mac);
    }
    let path = Path::new(path);
    let root = path.parent().map_or_default(PathBuf::from);
    windows(host(root), path, arguments).map(Stage::Windows)
}

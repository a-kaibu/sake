//! 試験のゲストを置いて動かす道具。

use std::path::{Path, PathBuf};
use crate::common::{Ran, repository, run_args};
use sake::run::{Options, Program};
use sake_host_native::NativeHost;
use sake_testkit::{EXIT_DURING_READ, HEADLESS, HEADLESS_DATA, WINDOW, GDI, INPUT, GUI};

/// 試験のゲストとデータを置いたディレクトリ。
pub fn guests(name: &str) -> PathBuf {
    let dir = repository().join("target/node-test").join(name);
    // 前の実行がゲストに残させたファイルは、記憶域の答えを変えるので消す。
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    for (file, bytes) in [("headless.exe", HEADLESS), ("exit_during_read.exe", EXIT_DURING_READ), ("window.exe", WINDOW), ("gdi.exe", GDI), ("input.exe", INPUT), ("gui.exe", GUI), ("audio.exe", sake_testkit::AUDIO), ("ddraw.exe", sake_testkit::DDRAW), ("compute.exe", sake_testkit::COMPUTE), ("clock.exe", sake_testkit::CLOCK), ("benchclick.exe", sake_testkit::BENCHCLICK), ("folders.exe", sake_testkit::FOLDERS), ("movecopy.exe", sake_testkit::MOVECOPY), ("findfile.exe", sake_testkit::FINDFILE), ("hardlink.exe", sake_testkit::HARDLINK), ("setend.exe", sake_testkit::SETEND), ("data.txt", HEADLESS_DATA)] {
        std::fs::write(dir.join(file), bytes).unwrap();
    }
    dir
}

pub fn run(dir: &Path, exe: &str, reference: bool) -> Ran {
    run_args(dir, exe, reference, &[])
}

/// 仮想の時計の上で台本 `script` を届けるネイティブのホスト (記憶域の根は `dir`)。
pub fn scripted(dir: &Path, script: &str) -> NativeHost {
    NativeHost::new(dir.to_path_buf()).with_virtual_clock().with_script(sake_trace::text::inputs(script).unwrap()).with_output_to(std::rc::Rc::default())
}

/// ゲスト benchclick (`bytes`) の実行するものと、命令の上限 `limit` の設定。
pub fn benchclick(bytes: &[u8], limit: u64) -> (Program<'_>, Options) {
    let program = Program::exe(bytes).named(sake::run::ExeName::new("benchclick.exe").unwrap());
    (program, Options { code_page: sake::run::CodePage::Western, step_limit: limit, ..Options::default() })
}

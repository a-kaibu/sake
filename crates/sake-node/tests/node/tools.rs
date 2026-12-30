//! 試験のゲストを置いて動かす道具。

use std::path::{Path, PathBuf};
use crate::common::{Ran, repository, run_args};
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

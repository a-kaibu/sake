//! `guest/mac` の実行ファイルを作り、画面を操作しながら動かす。

use std::path::{Path, PathBuf};

use sake_core::exec::{Reference, WideExecutor};
use sake_files::Files;
use sake_files::store::InMemory;
use sake_guestmem::region::VecRegion;
use sake_host_fake::{Behavior, FakeHost};
use sake_mac::input::Whole;
use sake_mac::run::{self, Cpu, Options, Process, Progress, Spaces};
use sake_mac::stack::Contents;
use sake_scene::Selector;

/// `guest/mac/NAME.m` を x86-64 の macOS の実行ファイルにする。
pub fn build(name: &str, arc: bool) -> Vec<u8> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac");
    let made = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("messaging");
    sake_guestbuild::mac::objc(&source, &made, name, arc).unwrap()
}

/// 画面を操作しながら動かすアプリ。
pub struct Agent {
    pub host: FakeHost,
    spaces: Spaces<VecRegion>,
    pub process: Process,
    files: Files<InMemory>,
}

impl Agent {
    pub fn start(file: &[u8]) -> Self {
        let mut host = FakeHost::new(Behavior::default());
        let mut files = crate::common::files();
        let mut spaces = run::spaces(&mut host, WideExecutor::<Cpu>::start(&mut Reference), Options::default().limits).unwrap();
        let contents = Contents { path: b"/private/tmp/a", arguments: &[b"a"], environment: &[] };
        let mut process = Process::load(&mut spaces, &mut files, file, contents, Options::default()).unwrap();
        process.interact();
        Self { host, spaces, process, files }
    }

    /// 操作を待つか終わるまで進める。
    pub fn wait(&mut self) -> Progress {
        for _ in 0..10_000 {
            let progress = self.process.step(&mut self.spaces, &mut self.host, &mut Whole(b""), &mut Reference, &mut self.files, Options::default());
            match progress {
                Ok(Progress::Ran) => {}
                Ok(progress @ (Progress::Waiting | Progress::Over(_))) => return progress,
                Err(end) => return Progress::Over(end),
            }
        }
        Progress::Ran
    }

    pub fn press(&mut self, selector: &Selector) {
        let id = self.process.scene().find(selector).map(|element| element.id).unwrap();
        self.process.press(id.0).unwrap();
    }
}

/// 題が `title` のボタンの名指し。
pub fn button(title: &str) -> Selector {
    format!("button \"{title}\"").parse().unwrap()
}

//! Mac の実行を、エージェントの読む画面にする。画面は、sake の AppKit の窓と部品 ([`sake_mac`]) から作る。
//! 部品は点でなく名指しで押す (macOS のアクセシビリティの操作と同じ)。
//!
//! アプリの `run` は、起動の知らせの後、操作を待つ。押したボタンの動作は、次に `run` が進むときに送る。

use std::io::Read as _;
use std::path::Path;
use std::process::ExitCode;

use kome::Instant;
use sake::host::{Clock, Console, Control};
use sake::run::WideExecutor;
use sake_files::Files;
use sake_files::store::InMemory;
use sake_guestmem::region::VecRegion;
use sake_mac::Remembering;
use sake_mac::calls::Refused;
use sake_mac::end::End;
use sake_mac::input::Whole;
use sake_mac::run::{self, Cpu, Options, Process, Program, Progress, Spaces};
use sake_scene::keys::Chord;
use sake_scene::{Id, Scene};

use super::{Press, Screen, after, millis};

/// 一つの命令で進める仮想の時刻の上限。
const PATIENCE: kome::Duration = millis(10_000);

/// 実行中の Mac のアプリ。
pub(crate) struct Running<H> {
    host: H,
    spaces: Spaces<VecRegion>,
    process: Process,
    executor: Remembering,
    files: Files<InMemory>,
    options: Options,
    /// 最後に見た仮想の時刻。
    time: Instant,
}

/// `path` が Mach-O の実行ファイルか。読めなければ偽 (読めない理由は、実行する側が読むときに伝える)。
pub(crate) fn is_macho(path: &Path) -> bool {
    let mut magic = [0; 4];
    // (64 ビットの Mach-O と、複数の CPU の版を束ねた形)
    std::fs::File::open(path).and_then(|mut file| file.read_exact(&mut magic)).is_ok() && matches!(&magic, b"\xcf\xfa\xed\xfe" | b"\xca\xfe\xba\xbe")
}

/// `path` が `.app` の束 (`Contents/Info.plist` のあるディレクトリ) か。
pub(crate) fn is_bundle(path: &Path) -> bool {
    path.join("Contents/Info.plist").is_file()
}

/// 実行ファイル `program` を始める。
pub(crate) fn start<H: Clock + Console + Control>(mut host: H, mut files: Files<InMemory>, program: Program<'_>, options: Options) -> Result<Running<H>, Box<End>> {
    let mut executor = Remembering::default();
    let mut spaces = run::spaces(&mut host, WideExecutor::<Cpu>::start(&mut executor), options.limits)?;
    let mut process = Process::load(&mut spaces, &mut files, program.exe, program.contents, options)?;
    process.interact();
    Ok(Running { time: host.now(), host, spaces, process, executor, files, options })
}

/// 終わり方の終了コード。
pub(crate) fn code(end: End) -> ExitCode {
    ExitCode::from(byte(end))
}

/// shell と同じ終了コードの値。
const fn byte(end: End) -> u8 {
    match end {
        End::Exited(code) => code,
        End::Signaled(signal) => signal.number().saturating_add(128),
        End::Refused(_) | End::ArgumentsTooLong | End::Unsupported(_) | End::Aborted(_) | End::Host(_) => crate::NOT_EXITED,
    }
}

/// 画面の操作を断った理由。
const fn reason(refused: Refused) -> &'static str {
    match refused {
        Refused::NotPressable => "押せる部品でない",
        Refused::NoFocus => "文字を打つ欄が選ばれていない (click で欄を選ぶ)",
        Refused::Mixed => "混在のスイッチは、押した後の状態を macOS で測っていない",
        Refused::NotEditable => "中身を置き換えられる欄でない",
        Refused::NotNumber => "スライダーの値は数",
        Refused::NotColor => "色の欄は六桁の 16 進数",
        Refused::Unmeasured => "実機で測っていない選び方",
        Refused::BehindModal => "パネルが出ている間は、ほかの部品は押せない",
        Refused::Disabled => "今は押せないボタンか、選べない項目",
        Refused::BehindSheet => "シートが出ている窓の部品は押せない",
        Refused::ListOpen => "一覧が開いている間は、その一覧の項目だけ押せる",
        Refused::MenuOpen => "メニューが開いている間は、そのメニューの項目だけ押せる",
        Refused::Caret => "アプリが文字を入れた欄は、打った文字の入る所を macOS で測っていない",
    }
}

impl<H: Clock + Console + Control> Running<H> {
    /// アプリが操作を待つまで (`until` があれば、その時刻を過ぎてから) 進める。真偽は落ち着いたか。
    fn run_until(&mut self, until: Instant) -> Result<bool, Box<End>> {
        let since = self.host.now().max(until);
        loop {
            // (ゲストの標準入力は空)
            match self.process.step(&mut self.spaces, &mut self.host, &mut Whole(b""), &mut self.executor, &mut self.files, self.options) {
                Ok(Progress::Ran) => {}
                Ok(Progress::Waiting) => {
                    self.time = self.host.now();
                    if self.time >= until {
                        return Ok(true);
                    }
                    // (タイマーの鳴る時で止まり、鳴らしてから続ける)
                    let next = match self.process.deadline() {
                        Some(at) if at < until => at,
                        Some(_) | None => until,
                    };
                    self.host.sleep_until(next);
                }
                Ok(Progress::Over(end)) | Err(end) => return Err(Box::new(end)),
            }
            self.time = self.host.now();
            if self.time > after(since, PATIENCE) {
                return Ok(false);
            }
        }
    }
}

impl<H: Clock + Console + Control> Screen for Running<H> {
    type Ended = End;

    fn scene(&mut self) -> Scene {
        self.process.scene()
    }

    fn now(&self) -> Instant {
        self.time
    }

    fn click(&mut self, on: Press) -> Result<(), String> {
        let Press::Element(id) = on else { return Err("AppKit の部品は名指しで押す".to_owned()) };
        self.process.press(id.0).map_err(|refused| reason(refused).to_owned())
    }

    fn choose(&mut self, downs: u32) -> Result<(), String> {
        // (下向きの矢印を `downs` 回押すと、選んでいない一覧の `downs` 番目の項目を選ぶ)
        let index = downs.checked_sub(1).ok_or_else(|| reason(Refused::NotPressable).to_owned())?;
        self.process.choose_menu(index).map_err(|refused| reason(refused).to_owned())
    }

    fn type_text(&mut self, units: &[u16]) -> Result<(), String> {
        self.process.type_text(units).map_err(|refused| reason(refused).to_owned())
    }

    fn key(&mut self, _: Chord) -> Result<(), String> {
        Err("AppKit の画面はキーを打てない (文字は type、部品は click と menu で操作する)".to_owned())
    }

    fn set(&mut self, id: Id, units: &[u16]) -> Result<(), String> {
        self.process.set_value(id.0, units).map_err(|refused| reason(refused).to_owned())
    }

    fn settle(mut self, until: Instant) -> Result<(Self, bool), Box<End>> {
        let settled = self.run_until(until)?;
        Ok((self, settled))
    }

    fn close(self) {}

    fn status(ended: &End) -> u8 {
        byte(*ended)
    }

    fn ending(ended: &End) -> String {
        match *ended {
            End::Exited(code) => format!("exited {code}"),
            end @ (End::Signaled(_) | End::Refused(_) | End::ArgumentsTooLong | End::Unsupported(_) | End::Aborted(_) | End::Host(_)) => format!("stopped {end:?}"),
        }
    }
}

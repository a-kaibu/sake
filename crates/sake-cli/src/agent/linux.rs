//! Linux の実行を、エージェントの読む画面にする。画面は、sake の X サーバー ([`sake_x11`]) がゲストの描いた窓と文字から作る。
//!
//! ゲストは `DISPLAY=:0` で、抽象名前空間かファイルの `/tmp/.X11-unix/X0` につなぐ。このプロセスはホストの相手として待ち受けて、
//! ゲストの進みの合間に要求を X サーバーへ渡し、返事と出来事を返す。

use std::ffi::{CStr, CString};
use std::io::Read as _;
use std::path::Path;
use std::process::ExitCode;

use kome::Instant;
use crate::mount::Mount;
use sake::host::{Clock, Console, Control, WallClock};
use sake::run::Reference;
use sake_files::store::InMemory;
use sake_files::store::Store;
use sake_files::Failure;
use sake_geom::Point;
use sake_guestmem::region::VecRegion;
use sake_linux::disk::{Disk, Executable, home};
use sake_linux::end::End;
use sake_linux::input::Whole;
use sake_linux::machine::{I386, Machine};
use sake_linux::run::{Options, Processes, Progress, spaces};
use sake_linux::Spaces;
use sake_linux::stack::{Contents, Identity};
use sake_scene::{Id, Scene};
use sake_x11::keyboard::Stroke;
use sake_x11::{Client, Server, Unsupported};
use sake_dbus::bus::Peer;
use sake_atspi::Accessibility;

use super::{Press, Screen, after, millis};
use port::Port;

mod accessibility;
mod display;
mod port;

/// 一つの命令で進める仮想の時刻の上限。
const PATIENCE: kome::Duration = millis(10_000);
/// ゲストの利用者。
const IDENTITY: Identity = Identity { user: 1000, group: 1000, process: 2, parent: 1, process_group: 1, session: 1 };

type Cpu = I386<'static, Reference>;

/// 実行が終わった理由。
#[derive(Debug)]
pub(crate) enum Ended {
    /// プロセスが全て終わったか、sake の扱わないものに当たった。
    Guest(End),
    /// X サーバーが扱わない要求。
    Display(Unsupported),
    /// アクセシビリティのバスが扱わない使い方。
    Accessibility(sake_atspi::Stopped),
    /// ホストの相手の口が失敗した。
    Socket(Failure),
}

impl Ended {
    /// このプロセスの終了コード。
    pub(crate) fn code(&self) -> ExitCode {
        ExitCode::from(self.byte())
    }

    /// shell と同じ終了コードの値。
    const fn byte(&self) -> u8 {
        match self {
            Ended::Guest(End::Exited(code)) => *code,
            Ended::Guest(End::Signaled(signal)) => signal.number().saturating_add(128),
            Ended::Guest(End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_)) | Ended::Display(_) | Ended::Accessibility(_) | Ended::Socket(_) => crate::NOT_EXITED,
        }
    }
}

/// 実行中の Linux のプログラム。ホストとファイルの木は呼ぶ側が持ち、実行の後で見る。
pub(crate) struct Running<'a, H, S> {
    host: &'a mut H,
    // (Flux は `<Cpu as Machine>::Region` のままでは型を合わせられないので、実行器の置き場所の型を書く)
    spaces: Spaces<VecRegion>,
    processes: Processes<Cpu>,
    disk: &'a mut Disk<S>,
    display: Port<Server, Client>,
    accessibility: Port<Accessibility, Peer>,
    options: Options,
    /// 最後に見た仮想の時刻。
    time: Instant,
}

/// ゲストの標準入力は空。
const fn no_input() -> Whole<'static> {
    Whole(b"")
}

/// `path` が ELF の実行ファイルか。読めなければ偽 (読めない理由は、実行する側が読むときに伝える)。
pub(crate) fn is_elf(path: &Path) -> bool {
    let mut magic = [0; 4];
    std::fs::File::open(path).and_then(|mut file| file.read_exact(&mut magic)).is_ok() && magic == *b"\x7fELF"
}

/// ゲストの引数の並び。0 番目は実行ファイルの名前。
pub(crate) fn command_line(path: &Path, arguments: &[String]) -> Result<Vec<CString>, String> {
    let owned = |text: &str| CString::new(text).map_err(|error| format!("途中に 0 のある文字列は渡せない: {error}"));
    let mut words = vec![owned(path.to_str().ok_or("実行ファイルの名前が UTF-8 でない")?)?];
    for argument in arguments {
        words.push(owned(argument)?);
    }
    Ok(words)
}

/// 実行ファイルの名前 (引数の並びの 0 番目)。
fn program_name(words: &[CString]) -> Result<&CStr, String> {
    words.first().map(CString::as_c_str).ok_or_else(|| "実行ファイルの名前が無い".to_owned())
}

/// 実行ファイル `exe` を引数の並び `words` の 0 番目の名前で置き、`mounts` を写したファイルの木。
pub(crate) fn disk(wall: WallClock, words: &[CString], exe: &[u8], mounts: &[Mount]) -> Result<Disk<InMemory>, String> {
    let name = program_name(words)?;
    let mut disk = home(IDENTITY, wall, Executable { name, contents: exe }).map_err(|failure| format!("ファイルの木を作れない: {failure:?}"))?;
    for mount in mounts {
        mount.put(&mut disk)?;
    }
    Ok(disk)
}

/// `disk` の実行ファイルを引数の並び `words` で始める。始められなければその理由。
pub(crate) fn start<'a, H: Clock + Console + Control, S: Store>(
    host: &'a mut H,
    disk: &'a mut Disk<S>,
    words: &[CString],
    options: Options,
) -> Result<Result<Running<'a, H, S>, Box<Ended>>, String> {
    let name = program_name(words)?;
    let words: Vec<_> = words.iter().map(CString::as_c_str).collect();
    let display = display::listen(disk).map_err(|failure| format!("X サーバーの口を作れない: {failure:?}"))?;
    let accessibility = accessibility::listen(disk, IDENTITY.user)?;
    let options = Options { yields: true, ..options };
    let environment = [c"DISPLAY=:0", accessibility::ADDRESS];
    let contents = Contents { path: name, arguments: &words, environment: &environment, identity: IDENTITY };
    // 実行器は実行の終わりまで使う。大きさの無い型なので、確保しない。
    let mut machine = I386::new(Box::leak(Box::new(Reference)));
    let mut spaces = match spaces(host, machine.begin(), options.limits) {
        Ok(spaces) => spaces,
        Err(end) => return Ok(Err(Box::new(Ended::Guest(end)))),
    };
    Ok(match Processes::load(&mut spaces, host, &mut no_input(), disk, machine, contents, options) {
        Ok(processes) => Ok(Running { time: host.now(), host, spaces, processes, disk, display, accessibility, options }),
        Err(end) => Err(Box::new(Ended::Guest(end))),
    })
}

impl<H: Clock + Console + Control, S: Store> Running<'_, H, S> {
    /// X の出来事の時刻 (ミリ秒で、32 ビットで一周する)。
    const fn stamp(&self) -> u32 {
        let millis = self.time.nanos() / 1_000_000;
        let [first, second, third, fourth, ..] = millis.to_le_bytes();
        u32::from_le_bytes([first, second, third, fourth])
    }

    /// 溜まった出来事をゲストへ送る。
    fn deliver(&mut self) -> Result<(), String> {
        self.pump().map(|_| ()).map_err(|ended| format!("入力を渡せない: {ended:?}"))
    }

    /// X サーバーとアクセシビリティのバスの口を動かす。何かが動けば真。
    fn pump(&mut self) -> Result<bool, Box<Ended>> {
        let shown = self.display.pump(self.disk)?;
        let told = self.accessibility.pump(self.disk)?;
        Ok(shown || told)
    }

    /// 全てのプロセスが X サーバーの返事を待つまで (`until` があれば、その時刻を過ぎてから) 進める。真偽は落ち着いたか。
    fn run_until(&mut self, until: Instant) -> Result<bool, Box<Ended>> {
        let since = self.host.now().max(until);
        loop {
            match self.processes.advance(&mut self.spaces, self.host, &mut no_input(), self.disk, self.options) {
                Ok(Progress::Ran) => {
                    self.pump()?;
                }
                Ok(Progress::Waiting) => {
                    if !self.pump()? {
                        self.time = self.host.now();
                        if self.time >= until {
                            return Ok(true);
                        }
                        self.host.sleep_until(until);
                    }
                }
                Ok(Progress::Over(end)) | Err(end) => return Err(Box::new(Ended::Guest(end))),
            }
            self.time = self.host.now();
            if self.time > after(since, PATIENCE) {
                return Ok(false);
            }
        }
    }
}

impl<H: Clock + Console + Control, S: Store> Screen for Running<'_, H, S> {
    type Ended = Ended;

    fn scene(&mut self) -> Scene {
        self.display.protocol.scene()
    }

    fn now(&self) -> Instant {
        self.time
    }

    fn click(&mut self, on: Press) -> Result<(), String> {
        let Press::At(at) = on else { return Err("X の部品は点で押す".to_owned()) };
        let time = self.stamp();
        self.display.protocol.click(Point { x: at.x, y: at.y }, time).map_err(|what| format!("X サーバーが扱わない入力: {what:?}"))?;
        self.deliver()
    }

    fn choose(&mut self, _: u32) -> Result<(), String> {
        Err("Linux の画面にはメニューの行が無い".to_owned())
    }

    fn type_text(&mut self, units: &[u16]) -> Result<(), String> {
        let mut strokes = Vec::new();
        for &unit in units {
            let stroke = u8::try_from(unit).ok().and_then(Stroke::typing);
            strokes.push(stroke.ok_or_else(|| format!("打てない文字: U+{unit:04X}"))?);
        }
        for stroke in strokes {
            let time = self.stamp();
            self.display.protocol.type_stroke(stroke, time);
        }
        self.deliver()
    }

    fn set(&mut self, _: Id, _: &[u16]) -> Result<(), String> {
        Err("X の画面の欄は置き換えられない (click して type で打つ)".to_owned())
    }

    fn settle(mut self, until: Instant) -> Result<(Self, bool), Box<Ended>> {
        let settled = self.run_until(until)?;
        Ok((self, settled))
    }

    fn close(self) {}

    fn ending(ended: &Ended) -> String {
        match ended {
            Ended::Guest(End::Exited(code)) => format!("exited {code}"),
            Ended::Guest(end @ (End::Signaled(_) | End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_))) => format!("stopped {end:?}"),
            Ended::Display(what) => format!("stopped X サーバーが扱わない要求: {what:?}"),
            Ended::Accessibility(stopped) => format!("stopped アクセシビリティのバスが扱わない使い方: {stopped:?}"),
            Ended::Socket(failure) => format!("stopped sake の中の口の失敗: {failure:?}"),
        }
    }

    fn status(ended: &Ended) -> u8 {
        ended.byte()
    }
}

#[cfg(test)]
mod dst;

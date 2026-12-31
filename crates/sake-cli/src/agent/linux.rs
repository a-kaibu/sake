//! Linux の実行を、エージェントの読む画面にする。画面は、sake の X サーバー ([`sake_x11`]) がゲストの描いた窓と文字から作る。
//!
//! ゲストは `DISPLAY=:0` で、抽象名前空間かファイルの `/tmp/.X11-unix/X0` につなぐ。このプロセスはホストの相手として待ち受けて、
//! ゲストの進みの合間に要求を X サーバーへ渡し、返事と出来事を返す。

use std::ffi::{CStr, CString};
use std::io::Read as _;
use std::path::Path;

use kome::Instant;
use crate::mount::Mount;
use sake::host::{Clock, Console, Control, WallClock};
use sake::run::Reference;
use sake_files::store::InMemory;
use sake_files::store::Store;
use sake_geom::Point;
use sake_guestmem::region::VecRegion;
use sake_linux::disk::{Disk, Executable, home};
use sake_linux::input::Whole;
use sake_linux::machine::{I386, Machine};
use sake_linux::run::{Options, Processes, Progress, spaces};
use sake_linux::Spaces;
use sake_linux::stack::{Contents, Identity};
use sake_scene::{Id, Scene};
use sake_x11::keyboard::Stroke;
use sake_x11::{Client, Server};
use sake_dbus::bus::Peer;
use sake_atspi::Accessibility;

use super::{Press, Screen, after, millis};
pub(crate) use ended::Ended;
use port::Port;

mod accessibility;
mod display;
mod ended;
mod port;

/// 一つの命令で進める仮想の時刻の上限。
const PATIENCE: kome::Duration = millis(10_000);
/// ゲストの利用者。
const IDENTITY: Identity = Identity { user: 1000, group: 1000, process: 2, parent: 1, process_group: 1, session: 1 };

type Cpu = I386<'static, Reference>;

impl Ended {
    /// このプロセスの終了コード。
    pub(crate) fn code(&self) -> std::process::ExitCode {
        std::process::ExitCode::from(self.byte())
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
        mount.put(|path, what| disk.host_put(path, what))?;
    }
    Ok(disk)
}

/// エージェントの実行の設定。命令の数は実行の全体では切らない (命令ごとの仮想の時刻の上限 [`PATIENCE`] で切る。時刻は実行した命令で進む)。
pub(crate) fn options() -> Options {
    Options { step_limit: u64::MAX, ..Options::default() }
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

    /// ゲストを一度進めて、口を動かす。全てのプロセスが待っていて何も運べなければ真。
    fn step(&mut self) -> Result<bool, Box<Ended>> {
        let idle = match self.processes.advance(&mut self.spaces, self.host, &mut no_input(), self.disk, self.options) {
            Ok(Progress::Ran) => {
                self.pump()?;
                false
            }
            Ok(Progress::Waiting) => !self.pump()?,
            Ok(Progress::Over(end)) | Err(end) => return Err(Box::new(Ended::Guest(end))),
        };
        self.time = self.host.now();
        Ok(idle)
    }

    /// 全てのプロセスが X サーバーの返事を待つまで (`until` があれば、その時刻を過ぎてから) 進める。真偽は落ち着いたか。
    fn run_until(&mut self, until: Instant) -> Result<bool, Box<Ended>> {
        let since = self.host.now().max(until);
        loop {
            if self.step()? {
                if self.time >= until {
                    return Ok(true);
                }
                self.host.sleep_until(until);
                self.time = self.host.now();
            }
            if self.time > after(since, PATIENCE) {
                return Ok(false);
            }
        }
    }

    /// アクセシビリティのバスに登録したアプリの部品の木を読む。真偽は読み終えたか。
    fn read_tree(&mut self) -> Result<bool, Box<Ended>> {
        let since = self.host.now();
        self.accessibility.protocol.read().map_err(|stopped| Box::new(Ended::Accessibility(stopped)))?;
        while self.accessibility.protocol.busy() {
            // 呼び出しを運んで、アプリが返事を書くまで進める。
            self.pump()?;
            let idle = self.step()?;
            if idle {
                let deadline = after(since, PATIENCE);
                self.host.sleep_until(deadline);
                self.time = self.host.now();
            }
            if self.time > after(since, PATIENCE) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

impl<H: Clock + Console + Control, S: Store> Screen for Running<'_, H, S> {
    type Ended = Ended;

    fn scene(&mut self) -> Scene {
        let server = &self.display.protocol;
        self.accessibility.protocol.scene(server.scene(), |point| server.top_at(point))
    }

    fn now(&self) -> Instant {
        self.time
    }

    fn click(&mut self, on: Press) -> Result<(), String> {
        match on {
            Press::At(at) => {
                let time = self.stamp();
                self.display.protocol.click(Point { x: at.x, y: at.y }, time).map_err(|what| format!("X サーバーが扱わない入力: {what:?}"))?;
            }
            Press::Element(id) if self.accessibility.protocol.knows(id) => {
                self.accessibility.protocol.press(id).map_err(|stopped| format!("押せない: {stopped:?}"))?;
            }
            Press::Element(_) => return Err("X の部品は点で押す".to_owned()),
        }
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

    fn set(&mut self, id: Id, units: &[u16]) -> Result<(), String> {
        if !self.accessibility.protocol.knows(id) {
            return Err("X の画面の欄は置き換えられない (click して type で打つ)".to_owned());
        }
        let text = String::from_utf8(sake_scene::Text::new(units).to_wtf8()).map_err(|error| format!("対になっていないサロゲートは置けない: {error}"))?;
        self.accessibility.protocol.set_text(id, &text).map_err(|stopped| format!("置き換えられない: {stopped:?}"))?;
        self.deliver()
    }

    fn settle(mut self, until: Instant) -> Result<(Self, bool), Box<Ended>> {
        let settled = self.run_until(until)?;
        let read = self.read_tree()?;
        Ok((self, settled && read))
    }

    fn close(self) {}

    fn ending(ended: &Ended) -> String {
        ended.line()
    }

    fn status(ended: &Ended) -> u8 {
        ended.byte()
    }
}

#[cfg(test)]
mod dst;

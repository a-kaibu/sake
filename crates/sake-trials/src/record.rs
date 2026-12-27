//! 体験版の台本を Windows 実機で動かし、着いた画面を記録する。
//!
//! .github/workflows/trial-windows.yml が使い捨ての CI の Windows で動かす。マウスとキーボードを奪うので、使う人の PC では動かさない。成果物は公開
//! なので、画面の絵は書かず、升の色だけを書く。画面を見て操作を入れるのは guest/native/desktop.c。

use std::fs::{self, File};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use sake_guestbuild::guests;
use sake_raster::grid::{Grid, Part};
use sake_trials::arrival::Arrival;
use sake_trials::plan::{self, Act, Goal, Record, SAME, Screen, Step};
use sake_trials::table::{self, Trial};
use sake_trials::manifest;

use sake_guestbuild::tool::{at, fresh, output, read, remove, write};
use crate::runs::install;
use crate::store::Store;
use crate::SCENES;

const OUTPUTS: &str = "target/trials-windows";
const WORK: &str = "target/trials-run";
const BUILT: &str = "target/guest-build";
/// ボタンとキーを押している時間 (sake の側の crates/sake-drive/src/scenes.rs と同じ) と、画面を見る間隔。
const HOLD: Duration = Duration::from_millis(80);
const POLL: Duration = Duration::from_millis(100);
/// 変わった画面の記録に書く数の上限と、変わったとみなす違う升の数。
const FILMED: usize = 160;
const FILM_CELLS: u32 = 8;
/// マウスの左のボタンを押す・離す (MOUSEEVENTF)、キーを離す (KEYEVENTF_KEYUP)。
const LEFT_DOWN: u32 = 2;
const LEFT_UP: u32 = 4;
const KEY_UP: u32 = 2;

/// 撮り直す体験版を出す。同時に走るジョブの枠を PR の検査に残すため、多くても五つの組にする。
pub fn stale(trials: &[Trial]) -> Result<bool, String> {
    let mut parts: Vec<Vec<&str>> = vec![Vec::new(); 5];
    let mut found = Vec::new();
    for trial in trials {
        let dir = Path::new(SCENES).join(&trial.sha);
        let (plan, record) = (dir.join("plan.txt"), dir.join("windows.txt"));
        if !plan.is_file() {
            continue;
        }
        let recorded = if record.is_file() { Record::read(&read(&record)?).ok() } else { None };
        if recorded.is_none_or(|record| read(&plan).is_ok_and(|plan| record.plan != plan::digest(&plan, &trial.screen))) {
            found.push(trial.sha.as_str());
        }
    }
    for (part, sha) in (0..5).cycle().zip(found) {
        if let Some(part) = parts.get_mut(part) {
            part.push(sha);
        }
    }
    let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).map(|part| part.join(" ")).collect();
    println!("{}", serde_json::json!(parts));
    Ok(true)
}

/// 日本の時間帯にし、実行ファイルの隣の manifest を読ませる。
pub fn machine() -> Result<bool, String> {
    output(Command::new("tzutil").args(["/s", "Tokyo Standard Time"]))?;
    output(Command::new("reg").args(["add", r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\SideBySide", "/v", "PreferExternalManifest", "/t", "REG_DWORD", "/d", "1", "/f", "/reg:64"]))?;
    Ok(true)
}

/// 画面を見て操作を入れる手 (guest/native/desktop.c)。
struct Desktop {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

/// 見えた画面。
struct Seen {
    left: i32,
    top: i32,
    size: String,
    cells: Grid,
}

fn broken(error: std::io::Error) -> String {
    format!("画面の手と話せない: {error}")
}

impl Desktop {
    /// `folder` の下から起動した処理を見る手を起こす。
    fn open(helper: &Path, folder: &Path) -> Result<Self, String> {
        let mut folder = folder.as_os_str().to_owned();
        folder.push("\\");
        let mut child = Command::new(helper).env("SAKE_TRIAL_DIR", folder).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(broken)?;
        let (stdin, stdout) = (child.stdin.take().ok_or("画面の手の入力が無い")?, child.stdout.take().ok_or("画面の手の出力が無い")?);
        Ok(Self { child, stdin, stdout: BufReader::new(stdout) })
    }

    /// 命令を渡し、答えの行を返す。
    fn ask(&mut self, command: &str) -> Result<String, String> {
        self.stdin.write_all(format!("{command}\n").as_bytes()).and_then(|()| self.stdin.flush()).map_err(broken)?;
        let mut line = String::new();
        self.stdout.read_line(&mut line).map_err(broken)?;
        line.strip_suffix('\n').map(str::to_owned).ok_or_else(|| format!("画面の手が {command} の途中で終わった"))
    }

    /// 体験版の処理の数と、一番大きい窓の画面。
    fn look(&mut self) -> Result<(u32, Option<Seen>), String> {
        let line = self.ask("look")?;
        let numbers: Vec<i32> = line.split(' ').map(str::parse).collect::<Result<_, _>>().map_err(|_| format!("画面の手の答えを読めない: {line}"))?;
        let [games, left, top, width, height] = numbers[..] else { return Err(format!("画面の手の答えを読めない: {line}")) };
        let (games, width, height) = (games.unsigned_abs(), width.unsigned_abs(), height.unsigned_abs());
        let length = usize::try_from(u64::from(width).saturating_mul(u64::from(height)).saturating_mul(4)).map_err(|_| "画面が大きすぎる")?;
        let mut pixels = vec![0; length];
        self.stdout.read_exact(&mut pixels).map_err(broken)?;
        Ok((games, Grid::of(sake_raster::geom::Size { width, height }, &pixels).map(|cells| Seen { left, top, size: format!("{width}x{height}"), cells })))
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        // 体験版が動かなくても、次の体験版の邪魔をしないように必ず止める。手が既に終わっていれば、止める相手もいない。
        let stopped = self.ask("stop").and_then(|_| self.child.kill().map_err(broken)).and_then(|()| self.child.wait().map(drop).map_err(broken));
        if let Err(why) = stopped {
            eprintln!("体験版を止められない: {why}");
        }
    }
}

/// 台本を動かし、着いた画面を集める。
struct Player {
    desktop: Desktop,
    start: Instant,
    last: Option<Seen>,
    games: u32,
    filmed: Vec<Grid>,
    film: File,
    log: File,
    record: Record,
}

impl Player {
    fn say(&mut self, text: &str) -> Result<(), String> {
        let line = format!("{:8.2} {text}", self.start.elapsed().as_secs_f64());
        println!("{line}");
        writeln!(self.log, "{line}").map_err(|error| format!("log.txt: {error}"))
    }

    /// 今の画面を見る。変わっていれば film.txt に升の色を足す。
    fn look(&mut self) -> Result<Option<Grid>, String> {
        (self.games, self.last) = self.desktop.look()?;
        let Some(Seen { size, cells, .. }) = &self.last else { return Ok(None) };
        if self.filmed.len() < FILMED && self.filmed.last().is_none_or(|before| before.difference(cells, &Part::whole(), SAME.gap).cells > FILM_CELLS) {
            writeln!(self.film, "{} {size} {}", self.start.elapsed().as_millis(), cells.hex()).map_err(|error| format!("film.txt: {error}"))?;
            self.filmed.push(cells.clone());
        }
        Ok(Some(cells.clone()))
    }

    fn act(&mut self, act: Act) -> Result<(), String> {
        let (press, release) = match (act, &self.last) {
            (Act::Key { vk, scan }, _) => (format!("key {vk} {scan} 0"), format!("key {vk} {scan} {KEY_UP}")),
            (Act::Click { x, y }, Some(seen)) => {
                let place = |edge: i32, inside: u32| edge.saturating_add_unsigned(inside).cast_unsigned();
                self.desktop.ask(&format!("move {} {}", place(seen.left, x), place(seen.top, y)))?;
                (format!("button {LEFT_DOWN}"), format!("button {LEFT_UP}"))
            }
            (Act::Click { .. }, None) => return Ok(()),
        };
        self.desktop.ask(&press)?;
        thread::sleep(HOLD);
        self.desktop.ask(&release).map(drop)
    }

    /// 画面に着くまで見る (繰り返す操作があれば入れる)。着かなければ理由。
    fn arrive(&mut self, goal: &Goal, before: Option<Grid>) -> Result<Option<String>, String> {
        let millis = |count: u32| Duration::from_millis(u64::from(count));
        let (mut arrival, begun) = (Arrival::new(before, goal.still), Instant::now());
        let mut next = Duration::ZERO;
        while begun.elapsed() < millis(goal.within) {
            if let Some((every, act)) = goal.every
                && begun.elapsed() >= next
            {
                next = begun.elapsed().saturating_add(millis(every.get()));
                self.act(act)?;
            }
            let grid = self.look()?;
            if self.games == 0 {
                return Ok(Some("ゲームが終わった".to_owned()));
            }
            if arrival.see(u32::try_from(begun.elapsed().as_millis()).map_err(|_| "時間が長すぎる")?, grid.as_ref()) {
                let over = self.desktop.ask("over")?;
                if !over.is_empty() {
                    return Ok(Some(format!("ダイアログが出ている: {over}")));
                }
                if let Some(seen) = &self.last {
                    self.record.screens.insert(goal.name.clone(), Screen { size: seen.size.clone(), cells: seen.cells.clone() });
                }
                return Ok(None);
            }
            thread::sleep(POLL);
        }
        Ok(Some(format!("時間までに着かない{}", if arrival.moved() { "" } else { " (画面が変わらない)" })))
    }

    /// 台本を動かし、全て終われば真。
    fn play(&mut self, steps: &[Step]) -> Result<bool, String> {
        let mut before = None;
        for step in steps {
            let why = match step {
                Step::Wait(ms) => {
                    let begun = Instant::now();
                    while begun.elapsed() < Duration::from_millis(u64::from(*ms)) {
                        self.look()?;
                        thread::sleep(POLL);
                    }
                    None
                }
                Step::Act(act) => {
                    before = self.look()?;
                    self.act(*act)?;
                    None
                }
                Step::Arrive(goal) => {
                    let from = if goal.every.is_some() { self.look()? } else { before.take() };
                    let why = self.arrive(goal, from)?;
                    before = self.last.as_ref().map(|seen| seen.cells.clone());
                    why
                }
            };
            let about = match step {
                Step::Wait(ms) => format!("wait {ms}"),
                Step::Act(act) => act.to_string(),
                Step::Arrive(goal) => format!("arrive {}", goal.name),
            };
            self.say(&format!("{about}: {}", why.as_deref().unwrap_or("済み")))?;
            if why.is_some() {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// 起動する実行ファイルと同じ所の全ての実行ファイルの隣に、コードページ 932 の manifest を置く。
fn place_manifests(helper: &Path, folder: &Path) -> Result<(), String> {
    for entry in fs::read_dir(folder).map_err(at(folder))? {
        let path = entry.map_err(at(folder))?.path();
        let mut beside = path.clone().into_os_string();
        beside.push(".manifest");
        let beside = PathBuf::from(beside);
        if path.extension().is_none_or(|kind| !kind.eq_ignore_ascii_case("exe")) || beside.exists() {
            continue;
        }
        let own = Command::new(helper).env("SAKE_TRIAL_EXE", &path).output().map_err(broken)?;
        let xml = String::from_utf8(own.stdout).ok().filter(|_| own.status.success());
        write(&beside, &manifest::japanese(xml.as_deref()))?;
    }
    Ok(())
}

/// 一つの体験版の記録を取る。最後まで着けば真。
fn one(trial: &Trial, store: &Store, helper: &Path, kept: Option<&std::collections::BTreeSet<String>>) -> Result<bool, String> {
    let place = Path::new(OUTPUTS).join(&trial.sha);
    fresh(&place)?;
    let work = Path::new(WORK).join(&trial.sha);
    let layer = trial.layer.as_ref().ok_or("層がまだ無い")?;
    store.pull(layer, Path::new(WORK), &work)?;
    if let Some(kept) = kept {
        install(&work, kept)?;
    }
    let source = read(&Path::new(SCENES).join(&trial.sha).join("plan.txt"))?;
    let steps = plan::parse(&source)?;
    // 処理の実行ファイルの名前と比べるので、つなぎや短い名前の無い道筋にする (`\\?\` は付かない形に)。
    let real = fs::canonicalize(&work).map_err(at(&work))?;
    let real = real.to_str().map(|path| path.strip_prefix(r"\\?\").unwrap_or(path)).ok_or("道筋が UTF-8 でない")?;
    let exe = trial.exe.split('/').fold(PathBuf::from(real), |path, part| path.join(part));
    let folder = exe.parent().ok_or("実行ファイルのディレクトリが無い")?;
    place_manifests(helper, folder)?;
    let mut desktop = Desktop::open(helper, Path::new(real))?;
    let size = desktop.ask(&format!("resize {}", trial.screen.replace('x', " ")))?.replace(' ', "x");
    if size != trial.screen {
        return Err(format!("画面を {} にできない (今は {size})", trial.screen));
    }
    let create = |name: &str| File::create(place.join(name)).map_err(at(&place));
    let record = Record { plan: plan::digest(&source, &trial.screen), screens: std::collections::BTreeMap::new() };
    let mut player = Player { desktop, start: Instant::now(), last: None, games: 0, filmed: Vec::new(), film: create("film.txt")?, log: create("log.txt")?, record };
    let mut game = Command::new(&exe).current_dir(folder).spawn().map_err(at(&exe))?;
    let done = player.play(&steps)?;
    if done {
        write(&place.join("windows.txt"), &player.record.write(&steps))?;
    }
    drop(player);
    game.wait().map_err(at(&exe))?;
    remove(&work)?;
    Ok(done)
}

/// 体験版の記録を順に取る。
pub fn record(trials: &[&Trial]) -> Result<bool, String> {
    let (sources, built) = (Path::new("guest"), Path::new(BUILT));
    fs::create_dir_all(built).map_err(at(built))?;
    fs::create_dir_all(WORK).map_err(at(Path::new(WORK)))?;
    let helper = guests::helper(sources, built, &guests::libraries(sources, built)?, "desktop")?;
    let helper = std::path::absolute(&helper).map_err(at(&helper))?;
    let store = Store::open("pull")?;
    let installs = table::installs(&read(Path::new("docs/trial-installs.tsv"))?)?;
    let mut fine = true;
    for trial in trials {
        println!("::group::{}", trial.sha);
        let done = one(trial, &store, &helper, installs.get(&trial.sha));
        println!("::endgroup::");
        if let Err(why) = &done {
            eprintln!("FAIL      {}: {why}", trial.sha);
        }
        fine &= done.unwrap_or(false);
    }
    Ok(fine)
}

//! 確かめるゲストだけを作って動かし、出力・標準エラー・終了コードを Windows 実機の記録 (guest/<名前>.golden) と比べる道具。
//! リポジトリの頂で動かす。
//!
//! - `native-guest windows [windows-2025] ALL|<名前>...`: この Windows で動かす。`windows-2025` は CI の仮想機で、測った違い
//!   (guest/windows-2025) を当てた記録と比べる。
//! - `native-guest sake ALL|<名前>...`: sake の実ホスト (target/release/sake) で動かす。いつも元の記録と比べる。
//! - `native-guest guest <ディレクトリ> <名前>`: 作ってあるゲストを一つ動かし、出力をファイルに残す。[`Starter`] が起こす。
//!
//! sake-testkit の `sake-guest` は全てのゲストを作ってから自分に埋め込むので、一つを確かめるだけで 30〜50 秒かかった。

use std::fs::{self, File};
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Command, ExitCode, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use sake_guestbuild::{apart, each};
use sake_guestbuild::guests::{self, Guest, Libraries};
use sake_guestbuild::native::{Before, Candidate, FIRST_INPUTS, Ime, native_run, needed, recheck_set, uses_the_desktop};
use sake_guestbuild::record::{Measured, difference, matches};
use sake_guestbuild::tool::{self, at};

/// Microsoft Store の OpenGL の互換パックの番号。
const COMPATIBILITY_PACK: &str = "9NQPSL29BFFF";
/// ゲストの源。
const SOURCES: &str = "guest";
/// 作る途中のものの置き場。次の run へ引き継ぎ、変わらないものは作り直さない。
const BUILT: &str = "target/guest-build";
/// ゲストを動かすディレクトリ。
const PLACE: &str = "target/guest";
/// 初めに入力を送る二つのゲストを、選んだゲストを作る間に動かすディレクトリ。
const FIRST_PLACE: &str = "target/first-inputs";
/// 出力のファイルの置き場。
const OUTPUTS: &str = "target";
/// ゲストが読む DLL とデータ。
const BESIDE: [(&str, &str); 4] = [(BUILT, "dllbase.dll"), (BUILT, "capture_owner_image.dll"), (BUILT, "dllmod.dll"), (SOURCES, "data.txt")];
/// 一つのゲストを動かす時間の上限。
const LIMIT: Duration = Duration::from_secs(120);
/// sake で並べて動かす組の数。
const WORKERS: usize = 4;
/// 既定の時計の割り込みの間隔 (100 ナノ秒の単位)。
const DEFAULT_TIMER: u32 = 156_250;
/// 時計が落ち着いたと見るまでに、既定の間隔が続く回数 (0.1 秒ごと) と、待つ回数の上限。
const STEADY: usize = 10;
const TIMER_POLLS: usize = 900;

const USAGE: &str = "使い方: native-guest windows [windows-2025] ALL|<名前>... | native-guest sake ALL|<名前>... | native-guest guest <ディレクトリ> <名前>";

/// `from/<name>` を `dir` へ `to` の名前で写す。
fn put(from: &str, name: &str, dir: &Path, to: &str) -> Result<(), String> {
    let from = Path::new(from).join(name);
    fs::copy(&from, dir.join(to)).map(drop).map_err(at(&from))
}

/// 実機と比べるゲスト (一覧の順) と、結合するライブラリ。
struct Workshop {
    guests: Vec<Guest>,
    libs: Libraries,
}

impl Workshop {
    fn open() -> Result<Self, String> {
        let (sources, built) = (Path::new(SOURCES), Path::new(BUILT));
        tool::places(built, &[PLACE, FIRST_PLACE].map(Path::new))?;
        Ok(Self { guests: guests::read(sources)?.into_iter().filter(|guest| guest.golden).collect(), libs: guests::libraries(sources, built)? })
    }

    /// 互換パックを入れた後で動かすゲストか。
    fn is_compat(&self, name: &str) -> bool {
        self.guests.iter().any(|guest| guest.name == name && guest.compat)
    }

    /// 引数の名前 (`ALL` は全て)。
    fn chosen<'a>(&'a self, names: &[&'a str]) -> Result<Vec<&'a str>, String> {
        if names == ["ALL"] {
            return Ok(self.guests.iter().map(|guest| guest.name.as_str()).collect());
        }
        match names.iter().find(|name| !self.guests.iter().any(|guest| guest.name == **name)) {
            Some(unknown) => Err(format!("{SOURCES}/guests.toml に実機と比べるゲスト {unknown} が無い")),
            None => Ok(names.to_vec()),
        }
    }

    /// `chosen` を確かめるために動かすゲストを作って `dir` へ置く。動かす順に返す。
    fn build(&self, dir: &Path, chosen: &[&str], before: Before) -> Result<Vec<&Guest>, String> {
        fs::create_dir_all(dir).map_err(at(dir))?;
        let (sources, built) = (Path::new(SOURCES), Path::new(BUILT));
        let names: Vec<&str> = self.guests.iter().map(|guest| guest.name.as_str()).collect();
        let wanted = needed(&names, chosen, before);
        let wanted: Vec<&Guest> = self.guests.iter().filter(|guest| wanted.contains(&guest.name.as_str())).collect();
        each(&wanted, |guest| guests::executable(sources, built, &self.libs, guest).map(drop))?;
        let mut candidates = Vec::new();
        for guest in &wanted {
            let exe = built.join(format!("{}.exe", guest.name));
            candidates.push(Candidate { name: &guest.name, desktop: uses_the_desktop(&fs::read(&exe).map_err(at(&exe))?) });
        }
        let run = native_run(&candidates, chosen, before);
        for (from, name) in BESIDE {
            put(from, name, dir, name)?;
        }
        let run: Vec<&Guest> = wanted.into_iter().filter(|guest| run.contains(&guest.name.as_str())).collect();
        for guest in &run {
            put(BUILT, &format!("{}.exe", guest.name), dir, &guest.file_name())?;
        }
        Ok(run)
    }
}

/// 動かした一つのゲスト。
struct Ran {
    /// 終了コード。時間切れなら `None`。
    code: Option<u32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// `command` を、標準入力に `stdin` を渡し、出力を `target/<名前>.txt` と `.err` に書かせて動かす。
fn run(mut command: Command, stdin: Stdio, text: Option<&str>, name: &str) -> Result<Ran, String> {
    let (stdout, stderr) = (Path::new(OUTPUTS).join(format!("{name}.txt")), Path::new(OUTPUTS).join(format!("{name}.err")));
    command.stdin(stdin).stdout(File::create(&stdout).map_err(at(&stdout))?).stderr(File::create(&stderr).map_err(at(&stderr))?);
    let failed = |error: std::io::Error| format!("{name}: 動かせない: {error}");
    let mut child = command.spawn().map_err(failed)?;
    if let (Some(mut pipe), Some(text)) = (child.stdin.take(), text) {
        pipe.write_all(text.as_bytes()).map_err(failed)?;
    }
    let id = child.id().to_string();
    let (sender, receiver) = mpsc::channel();
    // 待つ間に時計の割り込みを変えないように、期限はこのスレッドの一度の待ちで見る。
    let waiter = thread::spawn(move || sender.send(child.wait()));
    let status = receiver.recv_timeout(LIMIT);
    if status.is_err() {
        let (program, arguments): (&str, &[&str]) = if cfg!(windows) { ("taskkill", &["/F", "/T", "/PID", &id]) } else { ("kill", &["-9", &id]) };
        Command::new(program).args(arguments).stdout(Stdio::null()).status().map_err(failed)?;
    }
    waiter.join().map_err(|_| format!("{name}: 終わりを待つスレッドが止まった"))?.unwrap_or_default();
    let code = match status {
        Ok(status) => status.map_err(failed)?.code().map(|code| u32::from_ne_bytes(code.to_ne_bytes())),
        Err(_) => None,
    };
    Ok(Ran { code, stdout: fs::read(&stdout).map_err(at(&stdout))?, stderr: fs::read(&stderr).map_err(at(&stderr))? })
}

/// `dir` の中のゲストの実行ファイルの絶対の道筋。
fn placed(dir: &Path, guest: &Guest) -> Result<PathBuf, String> {
    let exe = dir.join(guest.file_name());
    std::path::absolute(&exe).map_err(at(&exe))
}

/// ゲストをこの Windows で動かす。
///
/// 標準入力の記録 (guest/nuldevice.golden の null.write など) は、読み書きできる NUL で取った。`Stdio::null()` は読むだけの NUL を渡し、
/// 書くと ERROR_ACCESS_DENIED になるので、自分で開く。
fn native(dir: &Path, guest: &Guest) -> Result<Ran, String> {
    let exe = placed(dir, guest)?;
    let mut command = Command::new(&exe);
    if let Some(dir) = exe.parent() {
        command.current_dir(dir);
    }
    command.args(&guest.arguments);
    let stdin = if guest.stdin.is_some() { Stdio::piped() } else { File::options().read(true).write(true).open("NUL").map_err(at(Path::new("NUL")))?.into() };
    run(command, stdin, guest.stdin.as_deref(), &format!("windows-{}", guest.name))
}

/// ゲストを sake の実ホストで動かす。機械のフォントは Windows 実機の C:\Windows\Fonts と同じファイル。書体の一覧は、比べる記録と同じく
/// 実機で測った全て。
fn on_sake(dir: &Path, guest: &Guest) -> Result<Ran, String> {
    let mut command = Command::new("target/release/sake");
    command.arg("run").arg(placed(dir, guest)?).args(["--fonts", "target/fonts", "--measured-font-list", "--codepage", &guest.codepage.to_string()]);
    if guest.undrawn_menus {
        command.arg("--undrawn-menus");
    }
    if guest.compat {
        command.arg("--opengl-driver");
    }
    if let Some(text) = &guest.stdin {
        let path = dir.join(format!("{}.stdin", guest.name));
        fs::write(&path, text).map_err(at(&path))?;
        command.arg("--stdin").arg(path);
    }
    if !guest.arguments.is_empty() {
        command.arg("--").args(&guest.arguments);
    }
    run(command, Stdio::null(), None, &format!("sake-{}", guest.name))
}

/// 動かした所。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Machine {
    Windows,
    /// CI の仮想機。
    Windows2025,
    Sake,
}

impl Machine {
    const fn name(self) -> &'static str {
        match self {
            Self::Windows | Self::Windows2025 => "Windows 実機",
            Self::Sake => "sake (実ホスト)",
        }
    }
}

/// 標準出力が記録に合うか。sake の実ホストは、一覧 (guest/<名前>.apart) の画素の差 1 を試験の照合と同じく許す。
fn stdout_matches(machine: Machine, guest: &Guest, golden: &[u8], got: &[u8]) -> Result<bool, String> {
    if machine == Machine::Sake && let Some(list) = apart::listed(Path::new(SOURCES), &guest.name)? {
        let text = |bytes| std::str::from_utf8(bytes).map_err(|error| format!("{}: {error}", guest.name));
        return Ok(apart::agrees(text(got)?, text(golden)?, &list));
    }
    let changes = Path::new(SOURCES).join("windows-2025").join(format!("{}.diff", guest.name));
    let changes = if machine == Machine::Windows2025 && changes.is_file() { Some(fs::read_to_string(&changes).map_err(at(&changes))?) } else { None };
    let measured = changes.as_deref().map(|changes| Measured { changes, two_ways: guest.two_ways, same: &guest.same });
    matches(golden, measured, got).map_err(|why| format!("{}: {why}", guest.name))
}

/// 記録と違えば、その差を出して `false`。
fn check(machine: Machine, guest: &Guest, ran: &Ran) -> Result<bool, String> {
    let (who, name) = (machine.name(), &guest.name);
    let read = |kind: &str| {
        let path = Path::new(SOURCES).join(format!("{name}.{kind}"));
        fs::read(&path).map_err(at(&path))
    };
    let golden = read("golden")?;
    let mut wrong = String::new();
    if !stdout_matches(machine, guest, &golden, &ran.stdout)? {
        wrong.push_str(&format!("標準出力:\n{}標準エラー: {}\n", difference(&golden, &ran.stdout), String::from_utf8_lossy(&ran.stderr)));
    }
    if guest.stderr {
        let golden = read("stderr")?;
        if golden != ran.stderr {
            wrong.push_str(&format!("標準エラー:\n{}", difference(&golden, &ran.stderr)));
        }
    }
    // sake の終了コードは、ホストの都合で下位 8 ビットに切り詰める。
    let code = if machine == Machine::Sake { guest.exit_code() & 0xFF } else { guest.exit_code() };
    if ran.code != Some(code) {
        wrong.push_str(&format!("終了コード: {code} でない: {}\n", ran.code.map_or_else(|| "時間切れ".to_owned(), |code| code.to_string())));
    }
    if wrong.is_empty() {
        println!("ok        {who} {name}");
    } else {
        eprintln!("{who} の {name} が記録と違う\n{wrong}");
    }
    Ok(wrong.is_empty())
}

/// 終了コードを残すファイル。
fn code_file(name: &str) -> PathBuf {
    Path::new(OUTPUTS).join(format!("windows-{name}.code"))
}

/// `guest`。動かしたゲストの終了コード (時間切れなら空) を [`code_file`] に書く。出力は [`run`] が残す。
fn guest(dir: &str, name: &str) -> Result<bool, String> {
    let guests = guests::read(Path::new(SOURCES))?;
    let guest = guests.iter().find(|guest| guest.name == name).ok_or_else(|| format!("{SOURCES}/guests.toml にゲスト {name} が無い"))?;
    let ran = native(Path::new(dir), guest)?;
    let file = code_file(name);
    fs::write(&file, ran.code.map_or_else(String::new, |code| code.to_string())).map_err(at(&file))?;
    Ok(true)
}

/// ゲストの起こし手 (guest/native/starter.c)。この道具の子孫でないプロセスで、一行ごとに `native-guest guest` を起こし、終わると一行を返す。
struct Starter {
    lines: ChildStdin,
    ends: BufReader<ChildStdout>,
    tool: PathBuf,
}

impl Starter {
    fn new(libs: &Libraries) -> Result<Self, String> {
        let exe = guests::helper(Path::new(SOURCES), Path::new(BUILT), libs, "starter")?;
        let tool = std::env::current_exe().map_err(|error| format!("自分の道筋が分からない: {error}"))?;
        let mut child = Command::new(&exe).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(at(&exe))?;
        let (Some(lines), Some(ends)) = (child.stdin.take(), child.stdout.take()) else {
            return Err("起こし手との管が無い".to_owned());
        };
        child.wait().map_err(at(&exe))?;
        Ok(Self { lines, ends: BufReader::new(ends), tool })
    }

    /// `dir` のゲストを動かす。
    fn run(&mut self, dir: &str, guest: &Guest) -> Result<Ran, String> {
        let (name, file) = (&guest.name, code_file(&guest.name));
        if file.exists() {
            fs::remove_file(&file).map_err(at(&file))?;
        }
        let failed = |error: std::io::Error| format!("{name}: 起こし手と話せない: {error}");
        writeln!(self.lines, "\"{}\" guest {dir} {name}", self.tool.display()).map_err(failed)?;
        if self.ends.read_line(&mut String::new()).map_err(failed)? == 0 {
            return Err(format!("{name}: 起こし手が終わった"));
        }
        let code = fs::read_to_string(&file).map_err(at(&file))?;
        let code = if code.is_empty() { None } else { Some(code.parse().map_err(|error| format!("{}: {error}", file.display()))?) };
        let output = |kind| Path::new(OUTPUTS).join(format!("windows-{name}.{kind}"));
        let (stdout, stderr) = (output("txt"), output("err"));
        Ok(Ran { code, stdout: fs::read(&stdout).map_err(at(&stdout))?, stderr: fs::read(&stderr).map_err(at(&stderr))? })
    }
}

/// 実機の設定を読み書きする実行ファイル。
struct Settings {
    timer: PathBuf,
    show_ime: PathBuf,
}

impl Settings {
    fn build(libs: &Libraries) -> Result<Self, String> {
        let helper = |name| guests::helper(Path::new(SOURCES), Path::new(BUILT), libs, name);
        Ok(Self { timer: helper("timer")?, show_ime: helper("showime")? })
    }

    /// 時計の割り込みが既定の間隔か。
    ///
    /// 間隔は機械で一つで、他のプロセスが timeBeginPeriod で細かくしている間は、頼んでいないプロセスの待ちも早く解ける (CI の runner で
    /// Sleep(1) が 2 ミリ秒で解けた)。その間の測りは既定の分解能の測りではない。
    fn default_timer(&self) -> Result<bool, String> {
        let status = Command::new(&self.timer).status().map_err(at(&self.timer))?;
        Ok(status.code().map(|code| u32::from_ne_bytes(code.to_ne_bytes())) == Some(DEFAULT_TIMER))
    }

    /// 既定の間隔が続くまで待つ。時間内に戻らなければ `false`。
    fn settle_timer(&self) -> Result<bool, String> {
        let mut steady = 0_usize;
        for _ in 0..TIMER_POLLS {
            steady = if self.default_timer()? { steady.saturating_add(1) } else { 0 };
            if steady >= STEADY {
                return Ok(true);
            }
            thread::sleep(Duration::from_millis(100));
        }
        eprintln!("時計の割り込みが既定の間隔に戻らない (他のプロセスが細かくしている)");
        Ok(false)
    }

    /// IME の状態の窓を出す設定を決める。
    fn set_ime(&self, ime: Ime) -> Result<(), String> {
        let wanted = match ime {
            Ime::Shown => "show",
            Ime::Hidden => "hide",
        };
        let status = Command::new(&self.show_ime).arg(wanted).status().map_err(at(&self.show_ime))?;
        if status.success() { Ok(()) } else { Err(format!("IME の状態の窓の設定を {wanted} にできない")) }
    }
}

/// この Windows での照合。
struct Native<'a> {
    machine: Machine,
    workshop: &'a Workshop,
    settings: Settings,
    starter: Starter,
    ime: Option<Ime>,
}

impl Native<'_> {
    /// 既定の分解能を測るゲスト。測った直後の間隔が既定でなければ、他のプロセスが時計を細かくしていた無効な測りなので、待ち直して測り直す
    /// (三度まで)。間隔が既定のままで記録と違えば、測り直さずに失敗にする。
    fn timed(&mut self, guest: &Guest) -> Result<Ran, String> {
        let golden = Path::new(SOURCES).join(format!("{}.golden", guest.name));
        let golden = fs::read(&golden).map_err(at(&golden))?;
        for _ in 0..2 {
            self.settings.settle_timer()?;
            let ran = self.starter.run(PLACE, guest)?;
            if stdout_matches(self.machine, guest, &golden, &ran.stdout)? || self.settings.default_timer()? {
                return Ok(ran);
            }
            eprintln!("{} の測りは無効 (測る間に他のプロセスが時計を細かくした)", guest.name);
        }
        self.settings.settle_timer()?;
        self.starter.run(PLACE, guest)
    }

    /// `run` を順に動かし、`chosen` のうち記録と違ったゲストの名前を返す。`chosen` に無いものは、確かめるゲストの前の状態を作るために動かすだけで、
    /// 比べない (入力を受けたプロセスが既にある二度目の input は、記録と違って当然)。
    fn compare<'g>(&mut self, run: &[&'g Guest], chosen: &[&str]) -> Result<Vec<&'g str>, String> {
        let mut differed = Vec::new();
        for guest in run {
            let wanted = Ime::of(&guest.name, self.workshop.guests.iter().map(|guest| guest.name.as_str()));
            if wanted.is_some() && wanted != self.ime {
                self.ime = wanted;
                wanted.map_or(Ok(()), |ime| self.settings.set_ime(ime))?;
            }
            let compared = chosen.contains(&guest.name.as_str());
            let ran = if compared && guest.timed { self.timed(guest)? } else { self.starter.run(PLACE, guest)? };
            if compared && !check(self.machine, guest, &ran)? {
                differed.push(guest.name.as_str());
            }
        }
        Ok(differed)
    }

    /// 選んだゲストを確かめ、最後まで記録と違ったものを返す。
    ///
    /// まず、初めに入力を送る二つだけを前に動かして確かめる。記録と違ったゲストのうち、記録を測ったときには他の窓のゲストも前に動いていたものは、
    /// 一覧で直前のゲストを動かした後で確かめ直す (前のゲストの残した状態が出力に出る。[`recheck_set`])。
    fn near<'g>(&mut self, chosen: &[&'g str]) -> Result<Vec<&'g str>, String> {
        let place = Path::new(PLACE);
        let workshop = self.workshop;
        let early = !chosen.iter().any(|name| FIRST_INPUTS.contains(name));
        let first = if early { workshop.build(Path::new(FIRST_PLACE), &FIRST_INPUTS, Before::Nothing)? } else { Vec::new() };
        let starter = &mut self.starter;
        // 二つは、選んだゲストを作る間に動かし終える (作るのも動かすのも 10 秒ほどかかる)。
        let mut run = thread::scope(|scope| {
            let running = scope.spawn(|| first.iter().try_for_each(|guest| starter.run(FIRST_PLACE, guest).map(drop)));
            let run = workshop.build(place, chosen, Before::Input);
            running.join().map_err(|_| "初めの入力のスレッドが止まった".to_owned())??;
            run
        })?;
        run.retain(|guest| !early || !FIRST_INPUTS.contains(&guest.name.as_str()));
        let differed = self.compare(&run, chosen)?;
        let (mut wrong, mut again) = (Vec::new(), Vec::new());
        for name in chosen.iter().filter(|name| differed.contains(name)) {
            let count = |before| workshop.build(place, &[name], before).map(|run| run.len());
            if count(Before::All)? > count(Before::Input)? { again.push(*name) } else { wrong.push(*name) }
        }
        if !again.is_empty() {
            println!("直前のゲストを動かしてから確かめ直す: {}", again.join(" "));
            let names: Vec<&str> = workshop.guests.iter().map(|guest| guest.name.as_str()).collect();
            let run = workshop.build(place, &recheck_set(&names, &again), Before::Input)?;
            let differed = self.compare(&run, &again)?;
            wrong.extend(again.iter().filter(|name| differed.contains(name)));
        }
        Ok(wrong)
    }
}

/// `windows`。
fn windows(machine: Machine, names: &[&str]) -> Result<bool, String> {
    let workshop = Workshop::open()?;
    let (compat, chosen): (Vec<&str>, Vec<&str>) = workshop.chosen(names)?.into_iter().partition(|name| workshop.is_compat(name));
    let mut native = Native { machine, workshop: &workshop, settings: Settings::build(&workshop.libs)?, starter: Starter::new(&workshop.libs)?, ime: None };
    let plain = workshop.guests.iter().filter(|guest| !guest.compat).count();
    let mut fine = if chosen.len() == plain {
        let mut run = workshop.build(Path::new(PLACE), &chosen, Before::All)?;
        run.retain(|guest| !guest.compat);
        native.compare(&run, &chosen)?.is_empty()
    } else {
        chosen.is_empty() || native.near(&chosen)?.is_empty()
    };
    if !compat.is_empty() {
        if machine == Machine::Windows2025 {
            install_compatibility_pack()?;
        }
        let mut run = workshop.build(Path::new(PLACE), &compat, Before::Nothing)?;
        run.retain(|guest| compat.contains(&guest.name.as_str()));
        fine &= native.compare(&run, &compat)?.is_empty();
    }
    Ok(fine)
}

/// OpenGL の互換パック (Microsoft の OpenGLOn12) を入れる。CI の仮想機は毎回新しいので、後片付けは要らない。
fn install_compatibility_pack() -> Result<(), String> {
    let status = Command::new("winget")
        .args(["install", "--id", COMPATIBILITY_PACK, "--source", "msstore", "--accept-source-agreements", "--accept-package-agreements"])
        .status()
        .map_err(|error| format!("winget を起こせない: {error}"))?;
    if status.success() { Ok(()) } else { Err(format!("OpenGL の互換パックを入れられない ({status})")) }
}

/// `sake`。C:\ は実行ファイルのディレクトリなので、並べて動かすゲストが互いのファイルを見ないように、組ごとに自分の写しで動かす。時間を測るゲストは、
/// 他の組が CPU を使い終わってから一つずつ動かす。
fn sake(names: &[&str]) -> Result<bool, String> {
    let workshop = Workshop::open()?;
    let run = workshop.build(Path::new(PLACE), &workshop.chosen(names)?, Before::Nothing)?;
    let run: Vec<&Guest> = run.into_iter().filter(|guest| !guest.measured_only).collect();
    let (alone, together): (Vec<&Guest>, Vec<&Guest>) = run.into_iter().partition(|guest| guest.timed);
    let worker = |number: usize, guests: &[&Guest]| -> Result<bool, String> {
        let dir = PathBuf::from(format!("{PLACE}-{number}"));
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(at(&dir))?;
        }
        fs::create_dir_all(&dir).map_err(at(&dir))?;
        for (_, name) in BESIDE {
            put(PLACE, name, &dir, name)?;
        }
        for guest in guests {
            put(PLACE, &guest.file_name(), &dir, &guest.file_name())?;
        }
        let mut fine = true;
        for guest in guests {
            fine &= check(Machine::Sake, guest, &on_sake(&dir, guest)?)?;
        }
        Ok(fine)
    };
    let fine = thread::scope(|scope| {
        let workers: Vec<_> = (0..WORKERS)
            .map(|number| {
                let mine: Vec<&Guest> = together.iter().copied().skip(number).step_by(WORKERS).collect();
                scope.spawn(move || worker(number, &mine))
            })
            .collect();
        workers.into_iter().map(|worker| worker.join().map_err(|_| "組のスレッドが止まった".to_owned())?).collect::<Result<Vec<bool>, String>>()
    })?;
    Ok(worker(0, &alone)? && fine.into_iter().all(|fine| fine))
}

/// 引数の求めた照合の結果。
fn answer(args: &[&str]) -> Result<bool, String> {
    match args {
        ["windows", "windows-2025", names @ ..] => windows(Machine::Windows2025, names),
        ["windows", names @ ..] => windows(Machine::Windows, names),
        ["sake", names @ ..] => sake(names),
        ["guest", dir, name] => guest(dir, name),
        _ => Err(USAGE.to_owned()),
    }
}

fn main() -> ExitCode {
    tool::main("native-guest", answer)
}

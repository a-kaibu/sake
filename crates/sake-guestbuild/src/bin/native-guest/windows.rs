//! Windows でゲストを走らせ、記録と比べる。

use super::*;

/// ゲストの起こし手 (guest/native/starter.c)。この道具の子孫でないプロセスで、一行ごとに子を起こし、終わると一行を返す。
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
        writeln!(self.lines, "\"{}\" {} {dir} {name}", self.tool.display(), launch::mode(guest)).map_err(failed)?;
        if self.ends.read_line(&mut String::new()).map_err(failed)? == 0 {
            return Err(format!("{name}: 起こし手が終わった"));
        }
        let code = fs::read_to_string(&file).map_err(at(&file))?;
        let code = if code.is_empty() { None } else { Some(code.parse().map_err(|error| format!("{}: {error}", file.display()))?) };
        output(&format!("windows-{name}"), code)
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
            let wanted = Ime::of(&guest.name, self.workshop.guests.iter().map(|guest| guest.name.as_str()), self.machine == Machine::Windows2025);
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

    /// 選んだゲストを確かめ、最後まで記録と違ったものを返す。全件を分けた組 (`part`) では確かめ直さず最初の差を返す。
    ///
    /// 初めの入力を再現する。変更による抜き取りで記録と違ったゲストのうち、記録を測ったときには他の窓のゲストも前に動いていたものは、
    /// 一覧で直前のゲストを動かした後で確かめ直す (前のゲストの残した状態が出力に出る。[`recheck_set`])。
    fn near<'g>(&mut self, chosen: &[&'g str], part: bool) -> Result<Vec<&'g str>, String> {
        let place = Path::new(PLACE);
        let workshop = self.workshop;
        let early = !chosen.iter().any(|name| FIRST_INPUTS.contains(name));
        let inputs = initial_input(workshop.guests.iter().map(|guest| guest.name.as_str()), chosen.first().copied().filter(|_| part));
        let first = if early { workshop.build(Path::new(FIRST_PLACE), &inputs, Before::Nothing)? } else { Vec::new() };
        let starter = &mut self.starter;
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
            if !part && count(Before::All)? > count(Before::Input)? { again.push(*name) } else { wrong.push(*name) }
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
pub(super) fn windows(machine: Machine, names: &[&str]) -> Result<bool, String> {
    let part = names.strip_prefix(&["--part"]);
    let workshop = Workshop::open()?;
    let (compat, chosen): (Vec<&str>, Vec<&str>) = workshop.chosen(part.unwrap_or(names))?.into_iter().partition(|name| workshop.is_compat(name));
    let mut native = Native { machine, workshop: &workshop, settings: Settings::build(&workshop.libs)?, starter: Starter::new(&workshop.libs)?, ime: None };
    let mut fine = if chosen.len() == workshop.guests.iter().filter(|guest| !guest.compat).count() {
        let mut run = workshop.build(Path::new(PLACE), &chosen, Before::All)?;
        run.retain(|guest| !guest.compat);
        native.compare(&run, &chosen)?.is_empty()
    } else {
        chosen.is_empty() || native.near(&chosen, part.is_some())?.is_empty()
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

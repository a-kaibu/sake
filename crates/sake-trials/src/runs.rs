//! 体験版を取って、sake で動かして照らす。

use std::collections::BTreeMap;
use std::fs;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

use sake_trials::bench::Numbers;
use sake_trials::plan;
use sake_trials::stage::{self, Reached};
use sake_trials::table::{self, Trial};

use sake_guestbuild::fonts::{FOLDER, MACHINE_FONTS};
use sake_guestbuild::tool::{at, fresh, output, read, remove, tell, walk, write};
use sha2::{Digest as _, Sha256};
use crate::store::Store;
use crate::{BENCH, SCENES, TRIALS, baseline};

/// 展開した体験版 (`<sha>/` と、取った層のダイジェスト `<sha>.layer`)。
const GAMES: &str = "target/trials";
/// 実行ごとの写し。
const COPIES: &str = "target/trials-run";
/// 記録と報告。
const OUTPUTS: &str = "target/trials-out";
const SAKE: &str = "target/release/sake";
const WASM: &str = "target/wasm32-unknown-unknown/release/sake_node.wasm";
/// 題名の画面に着くまでの実時間の上限 (秒)。題名の画面までは数十億命令ある。
const STAGE_SECONDS: u32 = 600;
const STAGES: &str = "docs/trial-stages.tsv";

fn absolute(path: impl AsRef<Path>) -> Result<PathBuf, String> {
    std::path::absolute(path.as_ref()).map_err(at(path.as_ref()))
}

/// 中身を確かめた、機械のフォントが過不足なく揃ったディレクトリ。体験版の実行はこれを受け取る。
struct Fonts(PathBuf);

impl Fonts {
    /// `folder` が `wanted` (名前と SHA-256) のフォントをちょうど持つか確かめる。sake は欠けたフォントがあっても止まらず、
    /// 別の字の寸法で先へ進むので、命令の数が黙って変わる。
    ///
    /// # 契約
    ///
    /// - 後: 返すのは `folder` の絶対の道筋 @test(only_the_exact_fonts_are_taken)
    /// - 拒む: 欠けたフォント、SHA-256 の違うフォント、`wanted` に無いフォントのファイル (.ttc .ttf .fon) @test(only_the_exact_fonts_are_taken)
    fn checked(folder: &Path, wanted: &[(&str, [u8; 32])]) -> Result<Self, String> {
        let again = "(sake-ci fonts で置き直す)";
        for (name, sum) in wanted {
            let path = folder.join(name);
            let bytes = fs::read(&path).map_err(|error| format!("{} が読めない {again}: {error}", path.display()))?;
            if Sha256::digest(&bytes).as_slice() != sum {
                return Err(format!("{} の中身が決めた物と違う {again}", path.display()));
            }
        }
        for entry in fs::read_dir(folder).map_err(at(folder))? {
            let path = entry.map_err(at(folder))?.path();
            let font = path.extension().and_then(|kind| kind.to_str()).is_some_and(|kind| ["ttc", "ttf", "fon"].iter().any(|font| kind.eq_ignore_ascii_case(font)));
            if font && !wanted.iter().any(|(name, _)| path.file_name().is_some_and(|file| file == *name)) {
                return Err(format!("{} は決めたフォントでない", path.display()));
            }
        }
        absolute(folder).map(Self)
    }

    fn machine() -> Result<Self, String> {
        Self::checked(Path::new(FOLDER), &MACHINE_FONTS)
    }
}

/// 写しを作る所。
struct Library {
    installs: BTreeMap<String, std::collections::BTreeSet<String>>,
}

impl Library {
    /// `trials` を置き場から取る。取った後に書かれたもの (体験版を直に動かしたゲームのセーブなど) があれば、実行が変わるので取り直す。
    fn open(trials: &[&Trial]) -> Result<Self, String> {
        let games = Path::new(GAMES);
        fs::create_dir_all(games).map_err(at(games))?;
        let mut store = None;
        for trial in trials {
            let (dir, mark) = (games.join(&trial.sha), games.join(format!("{}.layer", trial.sha)));
            let Some(layer) = &trial.layer else {
                // まだ置き場に置いていない行は、手元で展開したものだけで動かす。
                if dir.is_dir() {
                    continue;
                }
                return Err(format!("{} の層がまだ無い (sake-trials store のダイジェストを {TRIALS} に書く)", trial.sha));
            };
            if !is_untouched(&dir, &mark, layer)? {
                if store.is_none() {
                    store = Some(Store::open("pull")?);
                }
                if let Some(store) = &store {
                    store.pull(layer, games, &dir)?;
                }
                write(&mark, layer)?;
            }
        }
        Ok(Self { installs: table::installs(&read(Path::new("docs/trial-installs.tsv"))?)? })
    }

    /// 体験版のまっさらな写しを作り、実行ファイルの絶対の道筋を返す。インストーラーで入れる体験版は、入れた後の置き方にする。
    fn copy(&self, trial: &Trial, kind: &str) -> Result<PathBuf, String> {
        let work = Path::new(COPIES).join(format!("{}.{kind}", trial.sha));
        fresh(&work)?;
        output(Command::new("cp").arg("-a").arg(Path::new(GAMES).join(&trial.sha).join(".")).arg(&work))?;
        if let Some(kept) = self.installs.get(&trial.sha) {
            install(&work, kept)?;
        }
        absolute(work.join(&trial.exe))
    }

    fn discard(trial: &Trial, kind: &str) -> Result<(), String> {
        remove(&Path::new(COPIES).join(format!("{}.{kind}", trial.sha)))
    }
}

/// 取った体験版 `dir` が、層 `layer` を取ったときのままか。
fn is_untouched(dir: &Path, mark: &Path, layer: &str) -> Result<bool, String> {
    if !dir.is_dir() || !mark.is_file() || read(mark)? != layer {
        return Ok(false);
    }
    let changed = |path: &Path| fs::metadata(path).and_then(|data| data.modified()).map_err(at(path));
    let taken = changed(mark)?;
    for path in walk(dir)? {
        if changed(&path)? > taken {
            return Ok(false);
        }
    }
    Ok(true)
}

/// 写し `work` に `kept` のファイルだけを残し、空になったディレクトリも消す。無いファイルがあれば何も消さない。
pub fn install(work: &Path, kept: &std::collections::BTreeSet<String>) -> Result<(), String> {
    let kept: std::collections::BTreeSet<PathBuf> = kept.iter().map(|name| name.split('/').fold(work.to_owned(), |path, part| path.join(part))).collect();
    if let Some(missing) = kept.iter().find(|path| !path.is_file()) {
        return Err(format!("{} が無い", missing.display()));
    }
    for path in walk(work)? {
        if !path.is_dir() {
            if !kept.contains(&path) {
                fs::remove_file(&path).map_err(at(&path))?;
            }
        } else if path != work && fs::read_dir(&path).map_err(at(&path))?.next().is_none() {
            fs::remove_dir(&path).map_err(at(&path))?;
        }
    }
    Ok(())
}

/// `trials` を CPU の数だけ並べて `work` に渡し、結果を渡した順に返す。
fn each<T: Send>(trials: &[&Trial], work: impl Fn(&Trial) -> Result<T, String> + Sync) -> Result<Vec<T>, String> {
    let (next, done) = (AtomicUsize::new(0), Mutex::new(BTreeMap::new()));
    let workers = thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    let Some(trial) = trials.get(number) else { return };
                    let result = work(trial).map_err(|why| format!("{}: {why}", trial.sha));
                    done.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(number, result);
                }
            });
        }
    });
    done.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner).into_values().collect()
}

/// 体験版の実行ファイル `exe` を、そのディレクトリで動かす `sake prof` のコマンド。
fn sake(command: &str, exe: &Path, fonts: &Fonts) -> Result<Command, String> {
    let mut sake = Command::new(absolute(SAKE)?);
    sake.args(["prof", command]).arg(exe).arg("--fonts").arg(&fonts.0);
    if let Some(dir) = exe.parent() {
        sake.current_dir(dir);
    }
    Ok(sake)
}

/// 仮想の時計で動かす `sake prof run`。体験版へ届ける入力の台本 (docs/trial-input) があれば渡す。
fn sake_run(trial: &Trial, exe: &Path, fonts: &Fonts, steps: u64) -> Result<Command, String> {
    let mut sake = sake("run", exe, fonts)?;
    sake.args(["--virtual-clock", "--codepage", &trial.codepage, "--screen", &trial.screen, "--steps", &steps.to_string()]);
    let input = Path::new("docs/trial-input").join(format!("{}.txt", trial.sha));
    if input.is_file() {
        sake.arg("--input").arg(absolute(input)?);
    }
    Ok(sake)
}

/// `command` を、出力を `log` に書かせて動かす。終わればその成否。体験版は途中で扱わない使い方に当たって止まることがあり、それも測りのうち。
fn logged(command: &mut Command, log: &Path) -> Result<std::process::ExitStatus, String> {
    let file = fs::File::create(log).map_err(at(log))?;
    let other = file.try_clone().map_err(at(log))?;
    command.stdin(Stdio::null()).stdout(file).stderr(other).status().map_err(|error| format!("{} を起こせない: {error}", command.get_program().display()))
}

/// `sake prof <command> <record>` の出力を `out` に置き、返す。
fn told(command: &str, record: &Path, out: &Path) -> Result<String, String> {
    let bytes = output(Command::new(SAKE).args(["prof", command]).arg(record))?;
    let text = String::from_utf8(bytes).map_err(|_| format!("sake prof {command} の出力が UTF-8 でない"))?;
    write(out, &text)?;
    Ok(text)
}

/// 出力の置き場を用意する。
fn outputs() -> Result<PathBuf, String> {
    let dir = absolute(OUTPUTS)?;
    fs::create_dir_all(&dir).map_err(at(&dir))?;
    Ok(dir)
}

/// 継続ベンチ。
pub fn bench(trials: &[&Trial], update: bool) -> Result<bool, String> {
    let (fonts, library, out) = (Fonts::machine()?, Library::open(trials)?, outputs()?);
    let measured = each(trials, |trial| {
        let exe = library.copy(trial, "bench")?;
        let file = |kind: &str| out.join(format!("{}.{kind}", trial.sha));
        let started = Instant::now();
        let record = file("sakeprof");
        logged(sake_run(trial, &exe, &fonts, trial.steps.get())?.args(["--engine", "optimizing", "--every", "1000000", "-o"]).arg(&record), &file("log"))?;
        let seconds = started.elapsed().as_secs();
        told("triage", &record, &file("triage.json"))?;
        Ok((Numbers::of_summary(&told("summary", &record, &file("summary"))?), seconds))
    })?;
    let (mut fine, mut rows) = (true, String::new());
    for (trial, (numbers, seconds)) in trials.iter().zip(measured) {
        let shown = |key| numbers.shown(key);
        rows.push_str(&format!("| {} {} | {} | {} | {} | {} | {} | {} | {seconds} |\n", trial.sha, trial.about, trial.engine, trial.year, shown("end"), shown("steps.total"), shown("frames"), shown("missing.count")));
        let told = format!("{} {} {} ({} 命令、{seconds} 秒)", trial.sha, trial.engine, shown("end"), shown("steps.total"));
        let (before, got) = (baseline(&trial.sha)?, numbers.gated());
        let problems = if update {
            before.updated(got).map_or_else(|why| Ok(vec![why]), |new| write(&Path::new(BENCH).join(format!("{}.tsv", trial.sha)), &new.table()).map(|()| Vec::new()))?
        } else {
            before.compare(&got)
        };
        if problems.is_empty() {
            println!("ok        {told}");
        } else {
            fine = false;
            eprintln!("FAIL      {told} の数が基準と違う (互換や速さが変わったなら --update で書き直す):\n            {}", problems.join("\n            "));
        }
    }
    tell("GITHUB_STEP_SUMMARY", &format!("## 体験版の継続ベンチ\n\n| 体験版 | エンジン | 年 | 終わり方 | 命令 | 画面 | まだ無い関数 | 秒 |\n| --- | --- | --- | --- | --- | --- | --- | --- |\n{rows}"))?;
    Ok(fine)
}

/// 実行器どうしの比較。体験版が途中で扱わない使い方に当たって止まっても、そこまでの実行が同じなら成り立つ。
pub fn cross(trials: &[&Trial], part: NonZeroU64) -> Result<bool, String> {
    let (fonts, library, out) = (Fonts::machine()?, Library::open(trials)?, outputs()?);
    let same = each(trials, |trial| {
        let head = (trial.cross.get() / part).max(1);
        let file = |kind: &str| out.join(format!("{}.{kind}", trial.sha));
        let trace = file("trace");
        remove_file(&trace)?;
        let exe = library.copy(trial, "record")?;
        logged(sake_run(trial, &exe, &fonts, head)?.args(["--engine", "reference", "--no-guest", "-o"]).arg(file("reference.sakeprof")).arg("--record").arg(&trace), &file("reference.log"))?;
        let mut same = true;
        for engine in ["baseline", "optimizing"] {
            let (exe, log) = (library.copy(trial, engine)?, file(&format!("{engine}.cross.log")));
            let replayed = logged(sake("replay", &exe, &fonts)?.arg(&trace).args(["--engine", engine, "--no-guest", "--cross", "-o"]).arg(file(&format!("{engine}.sakeprof"))), &log)?;
            if replayed.success() {
                println!("ok        {} {engine} は参照実行器と同じ (頭 {head} 命令)", trial.sha);
            } else {
                eprintln!("FAIL      {} {engine} が参照実行器と違う ({})", trial.sha, log.display());
                same = false;
            }
        }
        ["record", "baseline", "optimizing"].iter().try_for_each(|kind| Library::discard(trial, kind))?;
        Ok(same)
    })?;
    Ok(same.into_iter().all(|same| same))
}

fn remove_file(path: &Path) -> Result<(), String> {
    if path.exists() { fs::remove_file(path).map_err(at(path)) } else { Ok(()) }
}

/// 体験版の場面。
enum Scene {
    /// 判定しない (理由は excluded.txt)。
    Excluded,
    /// sake の動かす台本。
    Program(String),
}

/// 体験版の場面を読む。形が正しくなければ理由。
fn scene(trial: &Trial) -> Result<Scene, String> {
    let dir = Path::new(SCENES).join(&trial.sha);
    let (excluded, plan) = (dir.join("excluded.txt").is_file(), dir.join("plan.txt"));
    if excluded {
        return if plan.exists() { Err(format!("判定しない体験版 {} に台本がある", trial.sha)) } else { Ok(Scene::Excluded) };
    }
    let program = plan::program(&read(&plan)?, &read(&dir.join("windows.txt"))?, &trial.screen);
    program.map(Scene::Program).map_err(|why| format!("{}: {why}", trial.sha))
}

/// 体験版が題名の画面に着くか。画面は成人向けのことがあるので、絵を書く口を持たない node/stage.mjs で動かす。
fn play(library: &Library, fonts: &Fonts, trial: &Trial, program: &str) -> Result<Reached, String> {
    let dir = absolute(Path::new(OUTPUTS).join("stages").join(&trial.sha))?;
    fresh(&dir)?;
    let (plan, report) = (dir.join("program.txt"), dir.join("report.txt"));
    write(&plan, program)?;
    let exe = library.copy(trial, "stages")?;
    let mut node = Command::new("timeout");
    node.args([&STAGE_SECONDS.to_string(), "node", "node/stage.mjs", WASM]).arg(&exe).arg(&fonts.0).arg(&plan).args([&trial.codepage, &trial.screen]).arg(&report);
    let status = logged(&mut node, &dir.join("run.log"))?;
    Library::discard(trial, "stages")?;
    // timeout は、時間が来て止めたときに 124 で終わる。
    if status.code() == Some(124) {
        return Ok(stage::timed_out(STAGE_SECONDS));
    }
    let text = if report.is_file() { read(&report)? } else { String::new() };
    stage::reached(&text).ok_or_else(|| format!("測定の報告が無いか途中で終わった ({})", dir.display()))
}

/// 題名の画面に着くか。判定しない体験版は台帳に載せず、合格にも不合格にも数えない。
pub fn stages(all: &[Trial], trials: &[&Trial], update: bool) -> Result<bool, String> {
    let mut programs = BTreeMap::new();
    for trial in all {
        if let Scene::Program(program) = scene(trial)? {
            programs.insert(trial.sha.as_str(), program);
        }
    }
    let judged: Vec<(&Trial, &String)> = trials.iter().filter_map(|trial| Some((*trial, programs.get(trial.sha.as_str())?))).collect();
    let ran: Vec<&Trial> = judged.iter().map(|(trial, _)| *trial).collect();
    let (fonts, library) = (Fonts::machine()?, Library::open(&ran)?);
    let reached = each(&ran, |trial| play(&library, &fonts, trial, programs.get(trial.sha.as_str()).ok_or("台本が無い")?))?;
    let path = Path::new(STAGES);
    let mut ledger = stage::ledger(&read(path)?)?;
    if update {
        ledger.extend(ran.iter().zip(&reached).map(|(trial, reached)| (trial.sha.clone(), reached.stage)));
        write(path, &stage::write_ledger(all.iter().map(|trial| trial.sha.as_str()), &ledger))?;
    }
    let mut fine = true;
    for unknown in ledger.keys().filter(|sha| !programs.contains_key(sha.as_str())) {
        fine = false;
        eprintln!("FAIL      {STAGES} の {unknown} は判定する体験版でない");
    }
    let mut rows = String::new();
    for (trial, Reached { stage, stopped }) in ran.iter().zip(&reached) {
        let want = ledger.get(&trial.sha).copied();
        let verdict = stage::verdict(want, *stage);
        let told = format!("{} {}: {} → {} ({stopped})", trial.sha, verdict.unwrap_or_else(|why| why), want.map_or("-", stage::Stage::name), stage.name());
        if verdict.is_ok() { println!("ok        {told}") } else { eprintln!("FAIL      {told}") }
        fine &= verdict.is_ok();
        rows.push_str(&format!("| {} | {} | {} |\n", trial.engine, stage.name(), told.replace('|', "\\|")));
    }
    tell("GITHUB_STEP_SUMMARY", &format!("| エンジン | 段 | 台帳との比べ |\n| --- | --- | --- |\n{rows}"))?;
    Ok(fine)
}

/// 置き場に無い体験版を、目録から落として置く。一覧の層と違うものを置いたら偽 (出したダイジェストを一覧に書いてコミットする)。
pub fn store(trials: &[Trial]) -> Result<bool, String> {
    let (store, scratch) = (Store::open("pull,push")?, Path::new("target/trials-store"));
    fs::create_dir_all(scratch).map_err(at(scratch))?;
    let mut pushed = String::new();
    for trial in trials {
        if let Some(layer) = &trial.layer
            && store.has(layer)?
        {
            println!("ok        {} は置き場にある", trial.sha);
            continue;
        }
        let fetched = output(Command::new(SAKE).args(["prof", "fetch", &trial.sha, "--cache", "target/mirror"]))?;
        let fetched = String::from_utf8(fetched).map_err(|_| "展開した所の名前が UTF-8 でない")?;
        // 一行目が展開したディレクトリ。続く行は実行ファイルの一覧。
        let dir = Path::new(fetched.lines().next().ok_or("展開した所が分からない")?);
        if !dir.join(&trial.exe).is_file() {
            return Err(format!("{}: 実行ファイル {} が {} に無い", trial.sha, trial.exe, dir.display()));
        }
        let layer = store.push(&trial.sha, dir, scratch)?;
        println!("{} を置いた ({layer})", trial.sha);
        if trial.layer.as_ref() != Some(&layer) {
            pushed.push_str(&format!("{}\t{layer}\n", trial.sha));
        }
    }
    if pushed.is_empty() {
        return Ok(true);
    }
    eprintln!("FAIL      {TRIALS} の layer の欄に書いてコミットする:\n{pushed}");
    tell("GITHUB_STEP_SUMMARY", &format!("## {TRIALS} に書く層のダイジェスト\n\n```\n{pushed}```\n"))?;
    Ok(false)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;

    use super::{Fonts, absolute, install, is_untouched};
    use sake_guestbuild::tool::walk;

    #[test]
    fn only_the_installed_files_remain() {
        let dir = sake_harness::Scratch::new("trials-install").unwrap();
        let work = dir.path().join("work");
        fs::create_dir_all(work.join("a/b")).unwrap();
        for name in ["setup.exe", "a/game.exe", "a/b/setup.dat"] {
            fs::write(work.join(name), "").unwrap();
        }
        let kept = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<BTreeSet<_>>();
        assert!(install(&work, &kept(&["a/game.exe", "gone"])).is_err());
        assert_eq!(walk(&work).unwrap().len(), 6);
        install(&work, &kept(&["a/game.exe"])).unwrap();
        assert_eq!(walk(&work).unwrap(), [work.join("a/game.exe"), work.join("a"), work.clone()]);
    }

    #[test]
    fn a_trial_written_after_it_was_taken_is_taken_again() {
        let dir = sake_harness::Scratch::new("trials-taken").unwrap();
        let (game, mark) = (dir.path().join("game"), dir.path().join("game.layer"));
        fs::create_dir(&game).unwrap();
        assert!(!is_untouched(&game, &mark, "sha256:00").unwrap());
        fs::write(&mark, "sha256:00").unwrap();
        assert!(is_untouched(&game, &mark, "sha256:00").unwrap());
        assert!(!is_untouched(&game, &mark, "sha256:11").unwrap());
        let taken = fs::metadata(&mark).unwrap().modified().unwrap();
        let save = fs::File::create(game.join("save.dat")).unwrap();
        save.set_modified(taken + std::time::Duration::from_secs(1)).unwrap();
        assert!(!is_untouched(&game, &mark, "sha256:00").unwrap());
    }

    #[test]
    fn only_the_exact_fonts_are_taken() {
        let dir = sake_harness::Scratch::new("trials-fonts").unwrap();
        let folder = dir.path();
        let sum = |bytes: &[u8]| <[u8; 32]>::from(<sha2::Sha256 as sha2::Digest>::digest(bytes));
        let wanted = [("a.ttf", sum(b"a")), ("b.fon", sum(b"b"))];
        // 一つずつ足して、そのたびに拒むわけを確かめる (空のわけは受け取る)。
        let steps: [(&str, &[u8], &str); 5] = [("a.ttf", b"a", "b.fon"), ("b.fon", b"other", "中身"), ("b.fon", b"b", ""), ("notes.txt", b"", ""), ("c.TTC", b"c", "c.TTC")];
        for (name, bytes, refused) in steps {
            std::fs::write(folder.join(name), bytes).unwrap();
            match Fonts::checked(folder, &wanted) {
                Ok(fonts) => assert!(refused.is_empty() && fonts.0 == absolute(folder).unwrap(), "{name}"),
                Err(why) => assert!(!refused.is_empty() && why.contains(refused), "{name}: {why}"),
            }
        }
    }
}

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
mod library;
use library::{Fonts, Library};
pub use library::install;
mod scenes;
pub use scenes::{stages, store};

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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;

    use super::{Fonts, absolute, install};
    use super::library::is_untouched;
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

//! 変更で走らせる CI (.github/workflows/ci.yml) のジョブ。
//!
//! 性能のゲートと体験版は、その基準・台本・測る仕掛けを変えたときだけ走らせ、製品の変更の影響は毎朝の run が確かめる (二つが PR の run の長さと
//! 枠の大半を占めていた)。

use std::collections::{BTreeMap, BTreeSet};

use crate::change::{Change, File};
use crate::flux::Checked;
use crate::guests::Compared;
use crate::pick::Choice;

/// 仕事の定義。
pub const CI: &str = ".github/workflows/ci.yml";
/// 一つの runner で走らせる試験の数。sake を最適化しない PR の試験は、四つの CPU で一本に 0.5 秒かかる。
const TESTS_PER_JOB: usize = 700;
/// 一つの runner で解く証明の数。一つで平均 2 秒だが 3 分近いものもあり、runner は crate を順に一つずつ解くので、数が多いと長い証明が後ろを待たせる
/// (500 個を一つの runner で解くと 16 分かかった)。
const PROOFS_PER_JOB: usize = 100;
/// 全ての試験を分ける数。
const ALL_TESTS: usize = 4;

/// 道の頭のどれかを変えたら走らせるジョブ。
const BY_PATH: [(&str, &[&str]); 7] = [
    ("oracle-cpu", &["crates/sake-cpu/", "crates/sake-x64/", "crates/sake-isa/", "crates/sake-num/", "crates/sake-harness/", "checks/x86-oracle/", "checks/testfloat/", "checks/sst/", "rust-toolchain.toml"]),
    ("oracle-types", &["crates/sake-win64/src/types/", "checks/win32-types/", "rust-toolchain.toml"]),
    ("arm64", &["crates/sake-linux/", "crates/sake-linux-core/", "crates/sake-arm64/", "crates/sake-process/", "crates/sake-files/", "crates/sake-testkit/build.rs", "crates/sake-testkit/src/linux.rs", "crates/sake-guestbuild/", "guest/linux/"]),
    ("bench", &[".cargo/config.toml", "rust-toolchain.toml", "node/bench", "crates/sake-ci/src/bench.rs", "crates/sake-bench/", "crates/sake-census/", "crates/sake-wasmi/", "docs/bench.json", "docs/memory-budget.json"]),
    ("cross", &["docs/trials.tsv", "docs/trial-input/", "crates/sake-trials/src/runs.rs"]),
    ("kikizake", &["docs/kikizake.rev", "crates/sake-ci/src/kikizake.rs", "crates/sake-ci/src/recorded.rs"]),
    ("shipped", &[".cargo/config.toml", "rust-toolchain.toml"]),
];
/// Chrome で動かす製品 (sake-node の wasm32) に入らない crate。新しい crate は、確かめる側に入る。
const NOT_SHIPPED: [&str; 14] = ["bench", "census", "ci", "cli", "harness", "host-fake", "host-native", "lint", "prof", "runner", "testkit", "trials", "wasmi", "win16"];

/// 体験版の一覧。行の頭が sha。
const TRIALS: [&str; 2] = ["docs/trials.tsv", "docs/trial-installs.tsv"];
/// 体験版の仕掛けを変えたときに、仕掛けが動くことを確かめる軽い数本。
const SAMPLE: &str = "SAMPLE";

/// 製品の wasm に入るソースか。
fn shipped(path: &str) -> bool {
    match path.strip_prefix("crates/").and_then(|path| path.split_once('/')) {
        Some((package, inside)) => !NOT_SHIPPED.iter().any(|name| package.strip_prefix("sake-") == Some(*name)) && ["src/", "build/", "build.rs", "Cargo.toml"].iter().any(|part| inside.starts_with(part)),
        None => ["Cargo.toml", "Cargo.lock", ".cargo/config.toml", "rust-toolchain.toml", "clippy.toml"].contains(&path),
    }
}

/// Cargo.toml の、作り方 (最適化の設定) を変えたか。
fn profiles_changed(change: &Change) -> bool {
    let profiles = |text: &Option<String>| text.as_deref().and_then(|text| text.parse::<toml::Table>().ok()).and_then(|manifest| manifest.get("profile").cloned());
    change.file("Cargo.toml").is_some_and(|file| profiles(&file.old) != profiles(&file.new))
}

/// ci.yml のジョブの名前 -> 本文。
fn bodies(text: Option<&str>) -> BTreeMap<&str, Vec<&str>> {
    let mut found: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut current = None;
    for line in text.unwrap_or("").lines().skip_while(|line| *line != "jobs:").skip(1) {
        if let Some(name) = line.strip_prefix("  ").and_then(|line| line.strip_suffix(':')).filter(|name| !name.starts_with([' ', '#'])) {
            current = Some(name);
        } else if let Some(name) = current {
            found.entry(name).or_default().push(line);
        }
    }
    found
}

/// 本文か、本文の使う部品 (.github/actions/) を変えたジョブ。中身の選び方によらず一度走らせ、変えた段が動くことをその PR で確かめる。
fn edited(change: &Change, ci: &str) -> BTreeSet<String> {
    let file = change.file(CI);
    let old = bodies(file.map_or(Some(ci), |file: &File| file.old.as_deref()));
    let actions: Vec<&str> = change.paths().filter_map(|path| path.strip_suffix("/action.yml")).collect();
    let uses = |line: &&str| actions.iter().any(|action| line.trim_end().ends_with(action));
    bodies(Some(ci)).into_iter().filter(|(name, body)| old.get(name) != Some(body) || body.iter().any(uses)).map(|(name, _)| name.to_owned()).collect()
}

/// 変えた行の体験版。`folders` は、sha を名前に持つファイルかディレクトリの置き場。
fn trials(change: &Change, folders: &[&str], tables: &[&str], rebuilt: bool) -> BTreeSet<String> {
    let named = change.files.iter().filter(|file| file.new.is_some()).filter_map(|file| folders.iter().find_map(|folder| file.path.strip_prefix(folder))?.split(['/', '.']).next());
    let mut found: BTreeSet<String> = named.map(str::to_owned).collect();
    for file in tables.iter().filter_map(|path| change.file(path)) {
        let rows: Vec<String> = file.added().filter(|row| !row.is_empty() && !row.starts_with('#')).filter_map(|row| row.split('\t').next()).map(str::to_owned).collect();
        found.extend(if rows.is_empty() { vec![SAMPLE.to_owned()] } else { rows });
    }
    if rebuilt || change.touches(&["crates/sake-trials/"]) {
        found.insert(SAMPLE.to_owned());
    }
    found
}

/// `count` 個を `room` 個までに分けた組の一覧 (`[1,2]`。JSON)。
fn shares(count: usize, room: usize) -> String {
    let numbers: Vec<String> = (1..=count.div_ceil(room).max(1)).map(|at| at.to_string()).collect();
    format!("[{}]", numbers.join(","))
}

/// 選んだものの、空白で区切った並び (全てなら `ALL`)。
#[must_use]
pub fn shown(choice: &Choice<BTreeSet<String>>) -> String {
    match choice {
        Choice::All => "ALL".to_owned(),
        Choice::Some(names) => names.iter().map(String::as_str).collect::<Vec<_>>().join(" "),
    }
}

/// 選んだ検査。
#[derive(Debug)]
pub struct Selected {
    /// 試験の数。
    pub tests: Choice<usize>,
    /// Rust の証明の数。
    pub proofs: usize,
    /// C の証明の数。
    pub c_proofs: usize,
    /// 篩型。
    pub flux: Choice<Checked>,
    /// 実機と実ホストのゲスト。
    pub guests: Compared,
}

/// ジョブの名前と、走らせるか (`true`・`false`) か、そのジョブへ渡す値。`change` が無ければ全て。`ci` は今の ci.yml。
#[must_use]
pub fn plan(change: Option<&Change>, selected: &Selected, ci: &str) -> BTreeMap<&'static str, String> {
    let everything = change.is_none();
    let none = Change::default();
    let change = change.unwrap_or(&none);
    let edited = if everything { BTreeSet::new() } else { edited(change, ci) };
    let mut wanted: BTreeMap<&'static str, bool> = BY_PATH.iter().map(|(name, paths)| (*name, change.touches(paths))).collect();
    let rebuilt = edited.contains("trials");
    let mut benched = trials(change, &["docs/trial-bench/", "docs/trial-input/"], &TRIALS, rebuilt);
    let mut staged = trials(change, &["docs/trial-scenes/"], &[TRIALS[0], TRIALS[1], "docs/trial-stages.tsv"], rebuilt || change.touches(&["node/sake.mjs", "node/stage.mjs"]));
    if everything {
        benched = BTreeSet::from(["ALL".to_owned()]);
        staged.clone_from(&benched);
    }
    let mut also = |name: &'static str, on: bool| *wanted.entry(name).or_default() |= on;
    also("test", !matches!(selected.tests, Choice::Some(0)));
    also("windows", !shown(&selected.guests.native).is_empty());
    also("sake-windows", !shown(&selected.guests.hosted).is_empty());
    also("kani", selected.proofs > 0 || selected.c_proofs > 0);
    also("flux", !matches!(&selected.flux, Choice::Some(checked) if checked.packages.is_empty()));
    also("wasm", change.paths().any(shipped));
    also("trials", !benched.is_empty());
    also("stages", !staged.is_empty());
    also("kikizake", rebuilt);
    let profiles = profiles_changed(change);
    also("bench", profiles);
    also("shipped", profiles || edited.contains("wasm"));
    let edited_oracle = edited.contains("oracle");
    also("oracle-cpu", edited_oracle);
    also("oracle-types", edited_oracle);
    let oracle = wanted.get("oracle-cpu") == Some(&true) || wanted.get("oracle-types") == Some(&true);
    wanted.insert("oracle", oracle);
    let mut plan: BTreeMap<&'static str, String> = wanted.into_iter().map(|(name, on)| (name, (on || everything || edited.contains(name)).to_string())).collect();
    let count = match selected.tests {
        Choice::All => ALL_TESTS * TESTS_PER_JOB,
        Choice::Some(count) => count,
    };
    plan.insert("test-shares", shares(count, TESTS_PER_JOB));
    plan.insert("kani-shares", shares(selected.proofs, PROOFS_PER_JOB));
    plan.insert("chosen-trials", benched.into_iter().collect::<Vec<_>>().join(" "));
    plan.insert("chosen-stages", staged.into_iter().collect::<Vec<_>>().join(" "));
    plan.insert("native-guests", shown(&selected.guests.native));
    plan.insert("hosted-guests", shown(&selected.guests.hosted));
    plan
}

/// 全件の実行 (毎朝・週次、手の起動も) を飛ばす、順番を待つ PR の CI の run の数。1、2 本は、始まる直前の run がいつもある。
pub const BUSY: u64 = 3;

#[cfg(test)]
mod tests {
    use super::*;

    /// `workflow` のジョブのうち、`gate` の答えを見ずに走るもの。
    fn ungated(workflow: &str) -> Vec<&str> {
        let jobs = workflow.split_once("\njobs:\n").map_or("", |(_, jobs)| jobs);
        let heads: Vec<(usize, &str)> = jobs.split_inclusive('\n').scan(0_usize, |at, line| {
            let start = *at;
            *at = at.saturating_add(line.len());
            Some((start, line))
        }).filter(|(_, line)| line.starts_with("  ") && !line.starts_with("   ") && line.trim_end().ends_with(':')).collect();
        let ends = heads.iter().skip(1).map(|(start, _)| *start).chain([jobs.len()]);
        heads.iter().zip(ends).map(|(&(start, head), end)| (head.trim().trim_end_matches(':'), &jobs[start..end])).filter(|(name, body)| *name != "gate" && !body.lines().any(|line| line.starts_with("    if:") && line.contains("needs.gate.outputs.run == 'true'"))).map(|(name, _)| name).collect()
    }

    #[test]
    fn every_scheduled_job_waits_for_the_gate() {
        for workflow in [include_str!("../../../.github/workflows/nightly.yml"), include_str!("../../../.github/workflows/weekly.yml")] {
            assert_eq!(ungated(workflow), Vec::<&str>::new());
            assert!(workflow.contains("run: sake-ci quiet "));
        }
        assert_eq!(ungated("on: x\njobs:\n  gate:\n    name: g\n  a:\n    if: needs.gate.outputs.run == 'true'\n  b:\n    needs: gate\n"), ["b"]);
    }
    use crate::change::edit;

    /// `workflow` のうち、同時の数を絞っていない組分けのジョブの数と、`gate` だけを待って一斉に始まるジョブの数。
    fn fan_out(workflow: &str) -> (usize, usize) {
        let uncapped = workflow.split("      matrix:\n").collect::<Vec<_>>().split_last().map_or(0, |(_, heads)| {
            heads.iter().filter(|head| !head.lines().last().is_some_and(|line| line.trim_start().starts_with("max-parallel: "))).count()
        });
        (uncapped, workflow.lines().filter(|line| *line == "    needs: gate").count())
    }

    #[test]
    fn a_full_run_takes_few_runners() {
        for workflow in [include_str!("../../../.github/workflows/nightly.yml"), include_str!("../../../.github/workflows/weekly.yml")] {
            let (uncapped, heads) = fan_out(workflow);
            assert_eq!(uncapped, 0);
            assert!(heads <= 2, "{heads} 本が一斉に始まる");
        }
        assert_eq!(fan_out("    needs: gate\n    strategy:\n      matrix:\n        a: 1\n    needs: gate\n    strategy:\n      max-parallel: 2\n      matrix:\n"), (1, 2));
    }

    /// `workflow` の組に分けるジョブ (`matrix.share`) のうち、main の毎時の run で二つずつに絞っていないもの。
    fn crowding(workflow: &str) -> usize {
        workflow.split("      matrix:\n        share: ").collect::<Vec<_>>().split_last().map_or(0, |(_, heads)| {
            heads.iter().filter(|head| !head.lines().last().is_some_and(|line| line.trim_start().starts_with("max-parallel: ${{ (github.event_name == 'push' || github.event.schedule == '7 * * * *') && 2 || "))).count()
        })
    }

    #[test]
    fn a_run_on_main_leaves_runners_for_pull_requests() {
        let ci = include_str!("../../../.github/workflows/ci.yml");
        assert!(ci.contains("\n  push:\n    branches: [main]\n"), "予定の実行は数時間遅れるので、合流もきっかけにする");
        // 毎時の run を見分ける式は、予定の時刻と同じ書き方でないと、毎時の run が全件になる。
        let hourly = ci.split_once("- cron: '").and_then(|(_, rest)| rest.split_once('\'')).map(|(cron, _)| format!("github.event.schedule == '{cron}'"));
        assert!(hourly.is_some_and(|hourly| ci.contains(&format!("SAKE_HOURLY: ${{{{ github.event_name == 'push' || {hourly} }}}}"))));
        // 呼ぶ側が許さない権限を呼ばれる側が求めると、毎朝の run が始まらない。
        assert!(ci.contains("actions: write") && include_str!("../../../.github/workflows/nightly.yml").contains("actions: write"));
        assert!(!ci.contains("event_name == 'schedule'"), "毎朝の run も schedule で知らされる");
        assert_eq!(crowding(include_str!("../../../.github/workflows/ci.yml")), 0);
        let free = "    strategy:\n      fail-fast: false\n      matrix:\n        share: x\n";
        let capped = "    strategy:\n      max-parallel: ${{ (github.event_name == 'push' || github.event.schedule == '7 * * * *') && 2 || 6 }}\n      matrix:\n        share: x\n";
        assert_eq!(crowding(&format!("{capped}{free}")), 1);
    }

    const JOBS: &str = "on: push\n\njobs:\n  bench:\n    steps:\n      - uses: ./.github/actions/apt\n        with: valgrind\n\n  oracle:\n    steps:\n      - run: a\n  wasm:\n    steps:\n      - run: b\n  trials:\n    steps:\n      - run: c\n";

    /// ワークスペースの外の crate は本体の crate に依存し、本体の依存を変えると lock が古くなる。変えたディレクトリだけを調べると、古い lock が
    /// 緑のまま main に入る (e3ca3096d1 の fuzz/Cargo.lock)。
    #[test]
    fn every_lock_outside_the_workspace_is_checked_whatever_changed() {
        let ci = include_str!("../../../.github/workflows/ci.yml");
        let (dirs, body) = ci.split_once("for dir in ").and_then(|(_, rest)| rest.split_once("; do\n")).unwrap_or_default();
        let checked = body.split_once("if [ -z \"$BASE\" ]").map_or("", |(before, _)| before);
        assert!(checked.contains("cargo metadata --locked --format-version 1 --manifest-path \"$dir/Cargo.toml\""));
        // 本体に依存する crate を足したら、ここにも足す。
        for dir in ["checks/arm64-oracle", "checks/x86-oracle", "checks/testfloat", "checks/sst", "checks/win32-types", "fuzz"] {
            assert!(dirs.split_whitespace().any(|listed| listed == dir), "{dir}");
        }
    }

    fn nothing() -> Selected {
        let none = || Choice::Some(BTreeSet::new());
        Selected { tests: Choice::Some(0), proofs: 0, c_proofs: 0, flux: Choice::Some(Checked::default()), guests: Compared { native: none(), hosted: none() } }
    }

    /// 走らせるジョブ。
    fn on(files: Vec<File>, ci: &str) -> String {
        plan(Some(&Change { files }), &nothing(), ci).into_iter().filter(|(_, value)| value == "true").map(|(name, _)| name).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_changed_path_runs_its_jobs() {
        for (path, wanted) in [
            ("README.md", ""),
            ("crates/sake/src/win/menu.rs", "wasm"),
            ("crates/sake-cpu/src/lib.rs", "oracle oracle-cpu wasm"),
            ("crates/sake-win64/src/types/win32.tsv", "oracle oracle-types wasm"),
            ("checks/sst/src/run.rs", "oracle oracle-cpu"),
            ("checks/sail-x86/driver.cpp", ""),
            ("crates/sake-new/build.rs", "wasm"),
            ("crates/sake-ci/src/lib.rs", ""),
            ("crates/sake-linux/src/lib.rs", "arm64 wasm"),
            ("guest/linux/cat.c", "arm64"),
            ("docs/perf.md", ""),
            ("docs/bench.json", "bench"),
            ("docs/kikizake.rev", "kikizake"),
            ("docs/trial-scenes/ab/plan.txt", "stages"),
            ("docs/trial-input/ab.txt", "cross trials"),
            ("crates/sake-trials/src/runs.rs", "cross stages trials"),
            ("rust-toolchain.toml", "bench oracle oracle-cpu oracle-types shipped wasm"),
            (".github/actions/apt/action.yml", "bench"),
        ] {
            assert_eq!(on(vec![edit(path, Some("a"), Some("b"))], JOBS), wanted, "{path}");
        }
    }

    #[test]
    fn a_job_whose_steps_changed_runs() {
        for (old, wanted) in [(JOBS.replace("push", "pull"), ""), (JOBS.replace("valgrind", "z3"), "bench"), (JOBS.replace("run: a", "run: x"), "oracle oracle-cpu oracle-types"), (JOBS.replace("run: b", "run: x"), "shipped wasm"), (JOBS.replace("run: c", "run: x"), "kikizake stages trials")] {
            assert_eq!(on(vec![edit(CI, Some(&old), Some(JOBS))], JOBS), wanted);
        }
    }

    #[test]
    fn only_how_things_are_built_makes_a_manifest_run_the_benchmark() {
        let manifest = "[workspace]\nmembers = []\n[profile.dev]\ndebug = 0\n";
        assert_eq!(on(vec![edit("Cargo.toml", Some(manifest), Some(&manifest.replace("[]", "[\"a\"]")))], JOBS), "wasm");
        assert_eq!(on(vec![edit("Cargo.toml", Some(manifest), Some(&manifest.replace('0', "1")))], JOBS), "bench shipped wasm");
    }

    #[test]
    fn only_the_changed_trials_run() {
        let rows = "# 体験版\naa11\t932\t100\nbb22\t932\t100\n";
        let table = |new: &str| edit("docs/trials.tsv", Some(rows), Some(new));
        for (file, benched, staged) in [
            (edit("docs/trial-bench/aa11.tsv", Some("a"), Some("b")), "aa11", ""),
            (edit("docs/trial-bench/aa11.tsv", Some("a"), None), "", ""),
            (edit("docs/trial-scenes/aa11/plan.txt", Some("a"), Some("b")), "", "aa11"),
            (table(&rows.replace("bb22\t932\t100", "bb22\t932\t200")), "bb22", "bb22"),
            (table(&rows.replace("体験版", "一覧")), SAMPLE, SAMPLE),
            (edit("node/stage.mjs", Some("a"), Some("b")), "", SAMPLE),
        ] {
            let shown = format!("{file:?}");
            let plan = plan(Some(&Change { files: vec![file] }), &nothing(), JOBS);
            assert_eq!([plan.get("chosen-trials"), plan.get("chosen-stages")], [Some(&benched.to_owned()), Some(&staged.to_owned())], "{shown}");
        }
    }

    #[test]
    fn without_a_change_everything_runs() {
        let guests = Compared { native: Choice::All, hosted: Choice::All };
        let plan = plan(None, &Selected { tests: Choice::All, proofs: 250, c_proofs: 3, flux: Choice::All, guests }, JOBS);
        assert!(plan.values().all(|value| value != "false"));
        assert_eq!(["kani-shares", "test-shares", "chosen-trials", "native-guests"].map(|name| plan.get(name).map(String::as_str)), [Some("[1,2,3]"), Some("[1,2,3,4]"), Some("ALL"), Some("ALL")]);
    }

    #[test]
    fn what_was_selected_runs_its_jobs() {
        let names = |names: &[&str]| Choice::Some(names.iter().map(|name| (*name).to_owned()).collect());
        let selected = Selected { tests: Choice::Some(701), proofs: 0, c_proofs: 1, flux: Choice::Some(Checked { packages: vec!["a".to_owned()], flags: String::new() }), guests: Compared { native: names(&["b", "c"]), hosted: names(&["b"]) } };
        let plan = plan(Some(&Change::default()), &selected, JOBS);
        assert_eq!(plan.iter().filter(|(_, value)| *value == "true").map(|(name, _)| *name).collect::<Vec<_>>(), ["flux", "kani", "sake-windows", "test", "windows"]);
        assert_eq!([plan.get("test-shares").map(String::as_str), plan.get("native-guests").map(String::as_str)], [Some("[1,2]"), Some("b c")]);
    }
}

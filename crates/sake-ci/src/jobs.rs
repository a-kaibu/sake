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
    ("bench", &[".cargo/config.toml", "rust-toolchain.toml", "node/bench", "node/browser/", "crates/sake-testkit/src/bin/sake-guest.rs", "crates/sake-ci/src/bench.rs", "crates/sake-bench/", "crates/sake-census/", "crates/sake-wasmi/", "docs/bench.json", "docs/memory-budget.json", "docs/perf-waivers/"]),
    ("cross", &["docs/trials.tsv", "docs/trial-input/", "crates/sake-trials/src/runs.rs"]),
    ("kikizake", &["docs/kikizake.rev", "crates/sake-ci/src/kikizake.rs", "crates/sake-ci/src/recorded.rs", "node/run.mjs"]),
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

/// Node の計測にだけ使い、計測する二つの実行ファイルを作るときには読まないもの。
#[must_use]
pub fn external_to_binaries(path: &str) -> bool {
    path.starts_with("node/") || path.starts_with("crates/sake-node/tests/") || matches!(path, "README.md" | "docs/browser.md" | "docs/measurements.md" | "docs/bench.json" | "docs/memory-budget.json" | "crates/sake-testkit/src/bin/sake-guest.rs")
}

/// 性能のゲートのうち、変更が届くもの。どちらにも入る crate や作り方を変えたら、前後を両方で比べる。
fn bench_parts(change: &Change, both: bool) -> &'static str {
    if !both && !change.files.is_empty() {
        if change.paths().all(|path| external_to_binaries(path) || path.starts_with("crates/sake-node/src/")) {
            return r#"["node"]"#;
        }
        if change.paths().all(|path| path.starts_with("crates/sake-bench/src/") || path.starts_with("crates/sake-census/src/")) {
            return r#"["counts"]"#;
        }
    }
    r#"["node","counts"]"#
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
    // LLVM の配布物と版は action.yml から呼ぶ install.rs にある。
    let actions: Vec<&str> = change.paths().filter_map(|path| match path {
        ".github/actions/llvm/install.rs" => Some(".github/actions/llvm"),
        _ => path.strip_suffix("/action.yml"),
    }).collect();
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
    /// この run で照らす kikizake のスイート (固定した版を変えたときは、これによらず全て)。
    pub kikizake: BTreeSet<&'static str>,
}

/// 一つで 5 分を超えるジョブ。PR では走らせず、main の毎時の run が前に通った所からの変更をまとめて確かめる。
pub const ON_MAIN: [&str; 3] = ["trials", "stages", "sake-windows"];

/// PR の run から、main で確かめるジョブを外す。
pub fn left_to_main(planned: &mut BTreeMap<&'static str, String>, event: &str) {
    if event == "pull_request" {
        for name in ON_MAIN {
            planned.insert(name, "false".to_owned());
        }
    }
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
    // ブロックの読み込みと実行は Node の計測と体験版の画面の両方で使う。
    let host = change.touches(&["node/sake.mjs", "node/runtime/"]);
    let mut benched = trials(change, &["docs/trial-bench/", "docs/trial-input/"], &TRIALS, rebuilt);
    let mut staged = trials(change, &["docs/trial-scenes/"], &[TRIALS[0], TRIALS[1], "docs/trial-stages.tsv"], rebuilt || host || change.touches(&["node/stage.mjs"]));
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
    // 固定した版か照らし方を変えたら全て、ほかは選んだスイートだけ (毎時の run が、変えた製品のコードの分を選ぶ)。
    let whole = rebuilt || change.touches(BY_PATH.iter().find(|(name, _)| *name == "kikizake").map_or(&[][..], |(_, paths)| *paths));
    also("kikizake", rebuilt || !selected.kikizake.is_empty());
    let profiles = profiles_changed(change);
    // V8 の翻訳方針を選ぶ場所や昇格の判定だけを変えても、回数と実行時間が変わる。
    let tiering = change.touches(&[
        "crates/sake-node/src/exports", "crates/sake-wasm/src/emit/profile.rs",
        "crates/sake-wasm/src/dispatch/run.rs", "crates/sake-wasm/src/dispatch/manage.rs",
    ]);
    also("bench", profiles || host || tiering);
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
    plan.insert("bench-parts", bench_parts(change, everything || edited.contains("bench")).to_owned());
    plan.insert("kani-shares", shares(selected.proofs, PROOFS_PER_JOB));
    // 空は全て。
    let chosen = if everything || whole || edited.contains("kikizake") { String::new() } else { selected.kikizake.iter().copied().collect::<Vec<_>>().join(" ") };
    plan.insert("kikizake-suites", chosen);
    plan.insert("chosen-trials", benched.into_iter().collect::<Vec<_>>().join(" "));
    plan.insert("chosen-stages", staged.into_iter().collect::<Vec<_>>().join(" "));
    plan.insert("native-guests", shown(&selected.guests.native));
    plan.insert("hosted-guests", shown(&selected.guests.hosted));
    plan
}

/// 全件の実行 (毎朝・週次、手の起動も) を飛ばす、順番を待つ PR の CI の run の数。1、2 本は、始まる直前の run がいつもある。
pub const BUSY: u64 = 3;

#[cfg(test)]
mod tests;

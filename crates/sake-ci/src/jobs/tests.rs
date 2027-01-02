use super::*;
use crate::change::edit;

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
    for workflow in [include_str!("../../../../.github/workflows/nightly.yml"), include_str!("../../../../.github/workflows/weekly.yml")] {
        assert_eq!(ungated(workflow), Vec::<&str>::new());
        assert!(workflow.contains("run: sake-ci quiet "));
    }
    assert_eq!(ungated("on: x\njobs:\n  gate:\n    name: g\n  a:\n    if: needs.gate.outputs.run == 'true'\n  b:\n    needs: gate\n"), ["b"]);
}

/// `workflow` のうち、同時の数を絞っていない組分けのジョブの数と、`gate` だけを待って一斉に始まるジョブの数。
fn fan_out(workflow: &str) -> (usize, usize) {
    let uncapped = workflow.split("      matrix:\n").collect::<Vec<_>>().split_last().map_or(0, |(_, heads)| {
        heads.iter().filter(|head| !head.lines().last().is_some_and(|line| line.trim_start().starts_with("max-parallel: "))).count()
    });
    (uncapped, workflow.lines().filter(|line| *line == "    needs: gate").count())
}

#[test]
fn a_full_run_takes_few_runners() {
    for workflow in [include_str!("../../../../.github/workflows/nightly.yml"), include_str!("../../../../.github/workflows/weekly.yml")] {
        let (uncapped, heads) = fan_out(workflow);
        assert_eq!(uncapped, 0);
        assert!(heads <= 2, "{heads} 本が一斉に始まる");
    }
    assert_eq!(fan_out("    needs: gate\n    strategy:\n      matrix:\n        a: 1\n    needs: gate\n    strategy:\n      max-parallel: 2\n      matrix:\n"), (1, 2));
}

/// `workflow` の組に分けるジョブ (`matrix.share`) のうち、main の毎時の run と枝で手で起動した run で二つずつに絞っていないもの。
fn crowding(workflow: &str) -> usize {
    workflow.split("      matrix:\n        share: ").collect::<Vec<_>>().split_last().map_or(0, |(_, heads)| {
        heads.iter().filter(|head| !head.lines().last().is_some_and(|line| line.trim_start().starts_with("max-parallel: ${{ (github.event_name == 'push' || github.event.schedule == '7 * * * *' || (github.event_name == 'workflow_dispatch' && github.ref != 'refs/heads/main')) && 2 || "))).count()
    })
}

#[test]
fn a_run_on_main_leaves_runners_for_pull_requests() {
    let ci = include_str!("../../../../.github/workflows/ci.yml");
    assert!(ci.contains("\n  push:\n    branches: [main]\n"), "予定の実行は数時間遅れるので、合流もきっかけにする");
    // 毎時の run を見分ける式は、予定の時刻と同じ書き方でないと、毎時の run が全件になる。
    let hourly = ci.split_once("- cron: '").and_then(|(_, rest)| rest.split_once('\'')).map(|(cron, _)| format!("github.event.schedule == '{cron}'"));
    assert!(hourly.is_some_and(|hourly| ci.contains(&format!("SAKE_HOURLY: ${{{{ github.event_name == 'push' || {hourly} }}}}"))));
    // 呼ぶ側が許さない権限を呼ばれる側が求めると、毎朝の run が始まらない。
    assert!(ci.contains("actions: write") && include_str!("../../../../.github/workflows/nightly.yml").contains("actions: write"));
    assert!(!ci.contains("event_name == 'schedule'"), "毎朝の run も schedule で知らされる");
    assert_eq!(crowding(include_str!("../../../../.github/workflows/ci.yml")), 0);
    let free = "    strategy:\n      fail-fast: false\n      matrix:\n        share: x\n";
    let capped = "    strategy:\n      max-parallel: ${{ (github.event_name == 'push' || github.event.schedule == '7 * * * *' || (github.event_name == 'workflow_dispatch' && github.ref != 'refs/heads/main')) && 2 || 6 }}\n      matrix:\n        share: x\n";
    assert_eq!(crowding(&format!("{capped}{free}")), 1);
}

/// ci.yml のジョブ `job` の打ち切りの分。
fn minutes(job: &str) -> Option<u64> {
    let ci = include_str!("../../../../.github/workflows/ci.yml");
    let (_, body) = ci.split_once(&format!("\n  {job}:\n"))?;
    body.split_once("timeout-minutes: ")?.1.lines().next()?.parse().ok()
}

/// 全件の run の実測は、試験の一組も Windows の照合も 50 分あまり。打ち切りがそれより短いと、毎朝の run が終わらない。
#[test]
fn a_full_run_has_time_to_finish() {
    for job in ["test", "windows"] {
        assert!(minutes(job).is_some_and(|minutes| minutes >= 75), "{job}");
    }
}

/// `workflow` のジョブのうち、Rust か Kani を用意するのに、ゲストを作る LLVM を用意しないもの。
fn without_llvm(workflow: &str) -> Vec<&str> {
    let jobs = workflow.split_once("\njobs:\n").map_or("", |(_, jobs)| jobs);
    let mut bodies: Vec<(&str, bool, bool)> = Vec::new();
    for line in jobs.lines() {
        if let Some(name) = line.strip_prefix("  ").filter(|name| !name.starts_with([' ', '#'])).and_then(|name| name.strip_suffix(':')) {
            bodies.push((name, false, false));
        }
        let Some((_, action)) = line.split_once("uses: ./.github/actions/") else { continue };
        let Some((_, builds, llvm)) = bodies.last_mut() else { continue };
        *builds |= matches!(action, "rust" | "kani");
        *llvm |= matches!(action, "llvm" | "test-tools");
    }
    bodies.into_iter().filter(|&(_, builds, llvm)| builds && !llvm).map(|(name, ..)| name).collect()
}

/// sake を作るジョブは sake-crt の build script が llvm-dlltool を呼ぶ。入れ忘れると、そのジョブが走る PR がすべて落ちる
/// (Kani は #2388、Flux は #2400 で直した)。
#[test]
fn every_job_that_builds_rust_has_llvm() {
    assert_eq!(without_llvm(include_str!("../../../../.github/workflows/ci.yml")), Vec::<&str>::new());
    let broken = "on: x\njobs:\n  flux:\n      - uses: ./.github/actions/rust\n  ok:\n      - uses: ./.github/actions/kani\n      - uses: ./.github/actions/llvm\n";
    assert_eq!(without_llvm(broken), ["flux"]);
}

/// 性能のゲートは 10 分を超えるので、PR の run では走らせず、main の run が前に確かめたコミットと比べる。
#[test]
fn bench_stays_off_pull_requests() {
    let ci = include_str!("../../../../.github/workflows/ci.yml");
    let job = ci.split_once("\n  bench:\n").and_then(|(_, rest)| rest.split_once("\n    steps:\n")).map_or("", |(job, _)| job);
    assert!(job.lines().any(|line| line.starts_with("    if:") && line.contains("github.event_name != 'pull_request'")));
}

/// 変異は一件に作り直しと試験で 3 分ほどかかる。一つの shard の件数が打ち切りに収まらないと、結果が一つも出ないまま赤になる。
#[test]
fn a_nightly_mutant_shard_fits_its_time() {
    let nightly = include_str!("../../../../.github/workflows/nightly.yml");
    let job = nightly.split_once("\n  mutants:\n").map_or("", |(_, job)| job);
    let number = |after: &str, end: char| job.split_once(after).and_then(|(_, rest)| rest.split_once(end)).and_then(|(number, _)| number.trim().parse::<u64>().ok());
    let (minutes, total, most) = (number("timeout-minutes:", '\n'), number("found > ", '?'), number("(found + 39) /", ':'));
    assert_eq!(total, most.map(|most| most * 8));
    assert!(most.zip(minutes).is_some_and(|(most, minutes)| most * 3 <= minutes), "{most:?} {minutes:?}");
}

const JOBS: &str = "on: push\n\njobs:\n  bench:\n    steps:\n      - uses: ./.github/actions/apt\n        with: valgrind\n\n  oracle:\n    steps:\n      - run: a\n  wasm:\n    steps:\n      - run: b\n  trials:\n    steps:\n      - run: c\n";

/// ワークスペースの外の crate は本体の crate に依存し、本体の依存を変えると lock が古くなる。変えたディレクトリだけを調べると、古い lock が
/// 緑のまま main に入る (e3ca3096d1 の fuzz/Cargo.lock)。
#[test]
fn every_lock_outside_the_workspace_is_checked_whatever_changed() {
    let ci = include_str!("../../../../.github/workflows/ci.yml");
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
    Selected { tests: Choice::Some(0), proofs: 0, c_proofs: 0, flux: Choice::Some(Checked::default()), guests: Compared { native: none(), hosted: none() }, kikizake: BTreeSet::new() }
}

/// 走らせるジョブ。
fn on(files: Vec<File>, ci: &str) -> String {
    plan(Some(&Change { files }), &nothing(), ci).into_iter().filter(|(_, value)| value == "true").map(|(name, _)| name).collect::<Vec<_>>().join(" ")
}

#[test]
fn benchmark_parts_follow_the_inputs_of_each_executable() {
    let parts = |paths: &[&str]| {
        let files = paths.iter().map(|path| edit(path, None, Some("b"))).collect();
        let plan = plan(Some(&Change { files }), &nothing(), JOBS);
        assert_eq!(plan.get("bench").map(String::as_str), Some("true"));
        plan.get("bench-parts").cloned().unwrap()
    };
    let host = "node/runtime/jit.mjs";
    let both = r#"["node","counts"]"#;
    assert_eq!(parts(&[host, "node/browser/run.mjs", "docs/bench.json"]), r#"["node"]"#);
    assert_eq!(parts(&[host, "crates/sake-node/src/host.rs"]), r#"["node"]"#);
    assert_eq!(parts(&["crates/sake-bench/src/main.rs"]), r#"["counts"]"#);
    for path in ["crates/sake-bench/src/main.rs", "crates/sake/src/lib.rs", "Cargo.lock", "guest/input.c", ".github/actions/apt/action.yml"] {
        assert_eq!(parts(&[host, path]), both);
    }
    assert_eq!(plan(None, &nothing(), JOBS).get("bench-parts").map(String::as_str), Some(both));
    assert!(!external_to_binaries("crates/sake-node/src/host.rs"));
    assert!(!external_to_binaries("crates/sake-node/Cargo.toml"));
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
        ("crates/sake-node/src/exports.rs", "bench wasm"),
        ("crates/sake-node/src/exports/measured.rs", "bench wasm"),
        ("crates/sake-wasm/src/emit/profile.rs", "bench wasm"),
        ("crates/sake-wasm/src/dispatch/run.rs", "bench wasm"),
        ("crates/sake-wasm/src/dispatch/manage.rs", "bench wasm"),
        ("crates/sake-wasm/tests/adapter.rs", ""),
        ("node/sake.mjs", "bench stages"),
        ("node/runtime/jit.mjs", "bench stages"),
        ("node/runtime/execution.mjs", "bench stages"),
        ("node/runtime/nested/host.mjs", "bench stages"),
        ("node/browser/host.mjs", "bench"),
        ("crates/sake-testkit/src/bin/sake-guest.rs", "bench"),
        ("node/browser/tests/mixed.mjs", "bench"),
        ("node/stage.mjs", "stages"),
        ("node/bench.mjs", "bench"),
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
fn the_llvm_installer_selects_its_consumers() {
    let ci = JOBS.replace("actions/apt", "actions/llvm");
    for file in ["install.rs", "action.yml"] {
        let path = format!(".github/actions/llvm/{file}");
        assert_eq!(on(vec![edit(&path, None, Some("b"))], &ci), "bench");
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
        (edit("node/runtime/jit.mjs", None, Some("b")), "", SAMPLE),
        (edit("node/browser/host.mjs", None, Some("b")), "", ""),
    ] {
        let shown = format!("{file:?}");
        let plan = plan(Some(&Change { files: vec![file] }), &nothing(), JOBS);
        assert_eq!([plan.get("chosen-trials"), plan.get("chosen-stages")], [Some(&benched.to_owned()), Some(&staged.to_owned())], "{shown}");
    }
}

#[test]
fn without_a_change_everything_runs() {
    let guests = Compared { native: Choice::All, hosted: Choice::All };
    let plan = plan(None, &Selected { tests: Choice::All, proofs: 250, c_proofs: 3, flux: Choice::All, guests, kikizake: BTreeSet::new() }, JOBS);
    assert!(plan.values().all(|value| value != "false"));
    assert_eq!(["kani-shares", "test-shares", "chosen-trials", "native-guests"].map(|name| plan.get(name).map(String::as_str)), [Some("[1,2,3]"), Some("[1,2,3,4]"), Some("ALL"), Some("ALL")]);
}

#[test]
fn what_was_selected_runs_its_jobs() {
    let names = |names: &[&str]| Choice::Some(names.iter().map(|name| (*name).to_owned()).collect());
    let selected = Selected { tests: Choice::Some(701), proofs: 0, c_proofs: 1, flux: Choice::Some(Checked { packages: vec!["a".to_owned()], flags: String::new() }), guests: Compared { native: names(&["b", "c"]), hosted: names(&["b"]) }, kikizake: BTreeSet::new() };
    let plan = plan(Some(&Change::default()), &selected, JOBS);
    assert_eq!(plan.iter().filter(|(_, value)| *value == "true").map(|(name, _)| *name).collect::<Vec<_>>(), ["flux", "kani", "sake-windows", "test", "windows"]);
    assert_eq!([plan.get("test-shares").map(String::as_str), plan.get("native-guests").map(String::as_str)], [Some("[1,2]"), Some("b c")]);
}

#[test]
fn pull_requests_leave_the_long_jobs_to_main() {
    let all = || ON_MAIN.iter().chain(&["lint", "clippy"]).map(|name| (*name, "true".to_owned())).collect::<BTreeMap<_, _>>();
    let mut planned = all();
    left_to_main(&mut planned, "push");
    assert_eq!(planned, all());
    left_to_main(&mut planned, "pull_request");
    assert_eq!(planned.iter().filter(|(_, on)| *on == "true").map(|(name, _)| *name).collect::<Vec<_>>(), ["clippy", "lint"]);
}

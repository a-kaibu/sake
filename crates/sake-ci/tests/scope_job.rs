//! ci.yml の `scope` ジョブ。ほかのジョブは全てこれに続くので、ここで打ち切られた run は何も確かめない。

const WORKFLOW: &str = include_str!("../../../.github/workflows/ci.yml");

/// `scope` ジョブの制限と、選ぶ段の制限 (分)。
fn limits(workflow: &str) -> Option<(u32, u32)> {
    let job = workflow.split_once("\n  scope:\n")?.1.split_once("\n  lint:\n")?.0;
    let minutes = |text: &str| text.lines().next()?.parse().ok();
    let whole = minutes(job.split_once("\n    timeout-minutes: ")?.1)?;
    let steps = job.split_once("\n      - id: jobs\n")?.1;
    let step = steps.split_once("\n      - ").map_or(steps, |(step, _)| step);
    Some((whole, minutes(step.split_once("\n        timeout-minutes: ")?.1)?))
}

/// ジョブの制限が先に切れると run は「取り消し」になり、main の CI が何日走らなくても赤くならない。
#[test]
fn a_selection_that_runs_too_long_fails_the_run() {
    let (job, step) = limits(WORKFLOW).unwrap();
    assert!(step + 3 <= job, "段の制限 {step} 分は、準備の分を残してジョブの制限 {job} 分より短くする");
    assert_eq!(limits(&WORKFLOW.replace("        timeout-minutes: 12\n", "")), None);
}

/// 道具を最適化せずに作ると、制限の内に選び終わらない。
#[test]
fn the_selecting_tool_is_built_optimized() {
    let tools = include_str!("../../../.github/actions/tools/action.yml");
    assert!(tools.contains("cargo build --release ") && tools.contains("/tools-build/release/"));
    assert!(tools.contains("'.github/actions/tools/action.yml') }}"), "作り方を変えたら、前に作ったものを使わない");
}

/// cache は公開のリポジトリでは誰の PR からも読めるので、Microsoft のファイルを入れない。
#[test]
fn nothing_kept_for_the_next_run_holds_microsoft_fonts() {
    assert!(sake_guestbuild::fonts::FOLDER.starts_with("target/"), "cache に残すのは target/ の全て");
    let keep = include_str!("../../../.github/actions/keep/action.yml");
    let (before, _) = keep.split_once("actions/cache/save").unwrap();
    assert!(before.contains(&format!("run: rm -rf {}\n", sake_guestbuild::fonts::FOLDER)), "残す前に消す");
}

/// 道具の鍵は、作るものに入るファイルを全て持つ。`include_str!` で取り込む源も。
#[test]
fn the_tools_are_keyed_by_what_goes_into_them() {
    let tools = include_str!("../../../.github/actions/tools/action.yml");
    for input in ["steps.outside.outputs.sum", "'crates/sake-ci/src/**'", "'crates/sake-guestbuild/src/**'", "'crates/sake-lint/src/**'"] {
        assert!(tools.contains(input), "{input}");
    }
    assert!(tools.contains(&format!("'{}'", sake_ci::broken::ALU)), "取り込む源");
}

/// Windows の照合は、道具を作り直さないなら Rust の版を取り寄せない。
#[test]
fn the_windows_job_prepares_llvm_with_the_preinstalled_compiler() {
    let job = WORKFLOW.split_once("\n  windows:\n").unwrap().1;
    let (before, _) = job.split_once("RUSTUP_HOME=").unwrap();
    assert!(before.contains("uses: ./.github/actions/llvm\n        env:\n          RUSTUP_TOOLCHAIN: stable\n"));
}

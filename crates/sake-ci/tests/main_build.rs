//! 合流のたびに main のビルドを確かめる workflow (.github/workflows/main-build.yml)。

const WORKFLOW: &str = include_str!("../../../.github/workflows/main-build.yml");

/// 欠けている決まり。
fn missing(workflow: &str) -> Vec<&'static str> {
    [
        "\n  push:\n    branches: [main]\n",
        // 枠は一つだけ使い、壊れたコミットを確かめている run を次の合流で取り消さない。
        "\n  group: main-build\n  cancel-in-progress: false\n",
        "run: cargo clippy --workspace --all-targets --locked -- -D warnings\n",
        "uses: ./.github/actions/report\n",
        // 待ちの間に入った合流も確かめる。
        "\n          ref: ${{ github.ref }}\n",
        // 直す担当の決め方を Issue の本文に出し、同じ修理と知らせが重ならないようにする。
        "note: >-\n",
    ]
    .into_iter()
    .filter(|rule| !workflow.contains(rule))
    .collect()
}

#[test]
fn every_merge_to_main_is_built() {
    assert_eq!(missing(WORKFLOW), Vec::<&str>::new());
    assert_eq!(missing(&WORKFLOW.replace("--all-targets ", "")), ["run: cargo clippy --workspace --all-targets --locked -- -D warnings\n"]);
}

/// run を起こしたコミットを確かめると、runner を待つ間に入った壊れが次の run まで見つからない。先端を確かめるので、知らせには
/// 確かめたコミットを書く。
#[test]
fn the_tip_of_main_is_checked_and_reported() {
    assert_eq!(missing(&WORKFLOW.replace("ref: ${{ github.ref }}", "")), ["\n          ref: ${{ github.ref }}\n"]);
    let report = include_str!("../../../.github/actions/report/action.yml");
    assert!(report.contains("sha=\"$(git rev-parse HEAD)\"") && !report.contains("$GITHUB_SHA"));
}

/// `workflow` が `made` の前に途中結果 `name` を戻し、後で残すか。
fn leaves(workflow: &str, name: &str, made: &str) -> Option<bool> {
    let (before, after) = workflow.split_once(made)?;
    let cache = format!("name: {name}\n");
    Some([(before, "uses: ./.github/actions/restore"), (before, cache.as_str()), (after, "uses: ./.github/actions/keep"), (after, cache.as_str())].iter().all(|(text, part)| text.contains(part)))
}

/// ci.yml のジョブ `name` (次のジョブ `next` の前まで) が、途中結果を残さないか。毎時の run も残すと、古いコミットのものが新しい名前で勝つ。
fn only_restores(name: &str, next: &str) -> Option<bool> {
    let ci = include_str!("../../../.github/workflows/ci.yml");
    let job = ci.split_once(&format!("\n  {name}:\n"))?.1.split_once(next)?.0;
    Some(job.contains(&format!("name: {name}\n")) && !job.contains("actions/keep"))
}

/// PR の戻す途中結果を、合流のたびに残す: clippy は main build、test と wasm は warm。
#[test]
fn every_merge_leaves_the_results_pull_requests_restore() {
    let warm = include_str!("../../../.github/workflows/warm.yml");
    assert_eq!(leaves(WORKFLOW, "clippy", "run: cargo clippy --workspace --all-targets --locked -- -D warnings"), Some(true));
    assert_eq!(leaves(warm, "wasm", "cargo clippy -p sake-node --target wasm32-unknown-unknown"), Some(true));
    assert_eq!(leaves(warm, "test", "run: sake-ci test-build"), Some(true));
    assert_eq!(leaves(WORKFLOW, "test", "run: sake-ci test-build"), None);
    assert_eq!(only_restores("clippy", "\n  test-wasm:\n"), Some(true));
    assert_eq!(only_restores("test", "\n  bench:\n"), Some(true));
    let cleanup = include_str!("../../../.github/workflows/caches.yml");
    assert!(cleanup.contains("workflows: [CI, main build, warm]"));
}

/// Windows の照合の戻す道具は、同じ runner の種類の job が main で作って残す (鍵は runner の OS を含む)。
#[test]
fn every_merge_leaves_the_tools_of_the_windows_job() {
    let warm = include_str!("../../../.github/workflows/warm.yml");
    let ci = include_str!("../../../.github/workflows/ci.yml");
    let job = |workflow: &'static str, name: &str| workflow.split_once(&format!("\n  {name}:\n")).map(|(_, rest)| rest);
    for job in [job(warm, "windows-tools"), job(ci, "windows")] {
        assert_eq!(job.map(|job| ["runs-on: windows-2025\n", "uses: ./.github/actions/tools\n"].map(|part| job.contains(part))), Some([true, true]));
    }
}

/// Node の試験用の wasm の途中結果は、warm が残し、PR の試験が test の途中結果と同じ組を戻して、同じ置き場で作る。
#[test]
fn node_tests_build_on_the_wasm_left_by_the_same_warm_run() {
    let warm = include_str!("../../../.github/workflows/warm.yml");
    let ci = include_str!("../../../.github/workflows/ci.yml");
    let restore = include_str!("../../../.github/actions/restore/action.yml");
    let (before, after) = warm.split_once("--release --locked --target-dir target-node\n").unwrap_or_default();
    assert!(before.contains("name: test\n") && before.contains("restore-keys: target-node-\n"));
    assert!(after.contains("uses: actions/cache/save@") && after.contains("key: target-node-${{ github.run_id }}\n"));
    // test の途中結果が見える時には、同じ run の wasm の途中結果がもうある。
    let saved = after.split_once("key: target-node-${{ github.run_id }}\n").map(|(_, rest)| rest);
    assert_eq!(saved.map(|rest| rest.contains("uses: ./.github/actions/keep") && rest.contains("name: test\n")), Some(true));
    assert!(restore.contains("key=target-node-${MATCHED##*-}") && restore.contains("key: ${{ steps.node.outputs.key }}\n"));
    assert!(ci.contains("SAKE_NODE_TARGET_DIR: target-node\n") && ci.contains("node: ${{ needs.scope.outputs.test-node == 'true'"));
}

/// 組に分ける job は、枝で手で起動した run では枠を二つまでしか使わない。
#[test]
fn a_run_started_by_hand_on_a_branch_leaves_the_slots_to_pull_requests() {
    let ci = include_str!("../../../.github/workflows/ci.yml");
    let limits: Vec<&str> = ci.lines().filter(|line| line.trim_start().starts_with("max-parallel:")).collect();
    assert_eq!(limits.len(), 3);
    assert!(limits.iter().all(|line| line.contains("github.event_name == 'workflow_dispatch' && github.ref != 'refs/heads/main'") && line.contains("&& 2 ||")), "{limits:?}");
}

/// main の全件で増えた赤は、CI が終わるたびに走る caches の job が Issue にする。
#[test]
fn new_reds_of_main_are_filed() {
    let cleanup = include_str!("../../../.github/workflows/caches.yml");
    assert!(["\n  issues: write\n", "uses: ./.github/actions/tools\n", "run: sake-ci reds\n"].iter().all(|part| cleanup.contains(part)));
}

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

/// `made` の後で main build が途中結果 `name` を残し、ci.yml の同じ名前のジョブは残さない。毎時の run も残すと、古いコミットのものが新しい名前で勝つ。
fn only_the_merge_leaves(name: &str, made: &str, next_job: &str) -> Option<bool> {
    let (before, after) = WORKFLOW.split_once(made)?;
    let cache = format!("name: {name}\n");
    let ci = include_str!("../../../.github/workflows/ci.yml");
    let job = ci.split_once(&format!("\n  {name}:\n"))?.1.split_once(next_job)?.0;
    Some([(before, "uses: ./.github/actions/restore"), (before, cache.as_str()), (after, "uses: ./.github/actions/keep"), (after, cache.as_str()), (job, cache.as_str())]
        .iter()
        .all(|(text, part)| text.contains(part))
        && !job.contains("actions/keep"))
}

#[test]
fn every_merge_leaves_the_results_pull_requests_restore() {
    assert_eq!(only_the_merge_leaves("clippy", "run: cargo clippy --workspace --all-targets --locked -- -D warnings", "\n  test-wasm:\n"), Some(true));
    assert_eq!(only_the_merge_leaves("test", "run: sake-ci test-build", "\n  bench:\n"), Some(true));
    let cleanup = include_str!("../../../.github/workflows/caches.yml");
    assert!(cleanup.contains("workflows: [CI, main build]"));
}

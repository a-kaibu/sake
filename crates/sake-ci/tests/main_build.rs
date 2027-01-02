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

/// PR の clippy が戻す途中結果は、合流のたびの main build だけが残す。毎時の run も残すと、古いコミットのものが新しい名前で勝つ。
#[test]
fn every_merge_leaves_the_results_pull_requests_restore() {
    let (before, after) = WORKFLOW.split_once("run: cargo clippy --workspace --all-targets --locked -- -D warnings").unwrap();
    assert!(before.contains("uses: ./.github/actions/restore") && before.contains("name: clippy\n"));
    assert!(after.contains("uses: ./.github/actions/keep") && after.contains("name: clippy\n"));
    let ci = include_str!("../../../.github/workflows/ci.yml");
    let job = ci.split_once("\n  clippy:\n").unwrap().1.split_once("\n  test-wasm:\n").unwrap().0;
    assert!(job.contains("name: clippy\n") && !job.contains("actions/keep"));
    let cleanup = include_str!("../../../.github/workflows/caches.yml");
    assert!(cleanup.contains("workflows: [CI, main build]"));
}

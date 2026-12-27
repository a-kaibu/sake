//! 合流のたびに main のビルドを確かめる workflow (.github/workflows/main-build.yml)。

const WORKFLOW: &str = include_str!("../../../.github/workflows/main-build.yml");

/// 欠けている決まり。
fn missing(workflow: &str) -> Vec<&'static str> {
    [
        "\n  push:\n    branches: [main]\n",
        // 枠は一つだけ使い、壊れたコミットを確かめている run を次の合流で取り消さない。
        "\n  group: main-build\n  cancel-in-progress: false\n",
        "run: cargo check --workspace --all-targets --locked\n",
        "uses: ./.github/actions/report\n",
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
    assert_eq!(missing(&WORKFLOW.replace("--all-targets ", "")), ["run: cargo check --workspace --all-targets --locked\n"]);
}

//! ci.yml の Windows の照合の時間の上限。

const CI: &str = include_str!("../../../.github/workflows/ci.yml");

/// ジョブ `windows` の時間の上限 (分)。
fn minutes(workflow: &str) -> Option<u32> {
    let (_, job) = workflow.split_once("\n  windows:\n")?;
    let (_, after) = job.split_once("\n    timeout-minutes: ")?;
    after.lines().next()?.parse().ok()
}

#[test]
fn every_record_can_be_compared_in_time() {
    // 全ての記録を比べるのは 30 分ほど。
    assert!(minutes(CI).is_some_and(|minutes| minutes >= 45));
    assert_eq!(minutes("jobs:\n  windows:\n    runs-on: x\n    timeout-minutes: 30\n"), Some(30));
}

//! 毎時の main の run を間引くときに、「この一時間に実行した run」と数えてよいもの。
//!
//! 待ち行列にある run の結果は `cancelled` でないが、まだ何も確かめていない。それを数えると、push が続く間は毎回自身を取り消し、どの run も
//! 走らない。

/// run のジョブの一覧を問う jq の式。一行が一つのジョブの「結果 名前」。
pub const JOBS: &str = ".jobs[] | \"\\(.conclusion) \\(.name)\"";

/// ジョブの一覧 `jobs` ([`JOBS`] の答え) の run が、間引きを通って走り始めたか。
#[must_use]
pub fn started(jobs: &str) -> bool {
    jobs.lines().any(|line| line == "success scope")
}

#[cfg(test)]
mod tests {
    use super::started;

    #[test]
    fn only_a_run_that_passed_the_scope_job_counts() {
        assert!(!started(""));
        assert!(!started("null scope"));
        assert!(!started("failure scope\nskipped test"));
        assert!(!started("success clippy"));
        assert!(started("success scope\nnull test\nfailure windows"));
    }
}

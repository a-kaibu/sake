//! main の全件の run の赤のうち、前の完走した run に無かったもの。赤が残っていても、増えた分が分かる。

use std::collections::BTreeSet;

use crate::again::failed_tests;

/// 落ちたジョブ `job` の記録 `log` の赤。試験のジョブは落ちた試験の名前、ほかは (組の番号を除いた) ジョブの名前。
#[must_use]
pub fn items(job: &str, log: &str) -> BTreeSet<String> {
    let name = job.rsplit_once(" (").filter(|(_, share)| share.trim_end_matches(')').parse::<u32>().is_ok()).map_or(job, |(name, _)| name);
    let tests: BTreeSet<String> = if name == "test" { failed_tests(log).map(|test| format!("test: {} {}", test.binary, test.name)).collect() } else { BTreeSet::new() };
    if tests.is_empty() { BTreeSet::from([name.to_owned()]) } else { tests }
}

/// `before` に無い `now` の赤を知らせる本文。増えていなければ無い。`at` はこの run の、`range` は前の run からの変更の URL。
#[must_use]
pub fn said(before: &BTreeSet<String>, now: &BTreeSet<String>, at: &str, range: &str) -> Option<String> {
    let new: Vec<String> = now.difference(before).map(|item| format!("- {item}")).collect();
    (!new.is_empty()).then(|| format!("全件の run {at} で、前の完走した run より増えた赤:\n\n{}\n\n起こした変更はこの範囲にある: {range}", new.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "2027 \u{1b}[31m     TIMEOUT\u{1b}[0m [  90.0s] sake::guests gl2slant::matches\n2027         FAIL [  1.0s] (3/9) sake::guests locks::matches";

    #[test]
    fn a_test_job_is_red_by_its_tests_and_other_jobs_by_their_names() {
        let tests = BTreeSet::from(["test: sake::guests gl2slant::matches".to_owned(), "test: sake::guests locks::matches".to_owned()]);
        assert_eq!(items("test (13)", LOG), tests);
        assert_eq!(items("test (13)", "error: could not compile"), BTreeSet::from(["test".to_owned()]));
        assert_eq!(items("bench (node)", LOG), BTreeSet::from(["bench (node)".to_owned()]));
        assert_eq!(items("kani (2)", LOG), BTreeSet::from(["kani".to_owned()]));
    }

    #[test]
    fn only_what_was_not_red_before_is_said() {
        let set = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<BTreeSet<_>>();
        assert_eq!(said(&set(&["a", "b"]), &set(&["a"]), "r", "c"), None);
        let body = said(&set(&["a"]), &set(&["a", "b"]), "r", "c");
        assert_eq!(body.map(|body| (body.contains("- b"), body.contains("- a"))), Some((true, false)));
    }
}

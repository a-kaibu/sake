//! main の全件の run の赤のうち、前の完走した run に無かったもの。赤が残っていても、増えた分が分かる。

use std::collections::BTreeSet;

use crate::again::failed_tests;

/// 完走した main の run を新しい順に尋ねる先。終わり方ごとに尋ねる: 完了 (`completed`) でまとめて尋ねると、合流のたびに取り消される run が一度の答えを
/// 埋め、比べる二つが答えに入らない。
pub const FINISHED: [&str; 2] = ["actions/workflows/ci.yml/runs?branch=main&status=success&per_page=2", "actions/workflows/ci.yml/runs?branch=main&status=failure&per_page=2"];

/// [`FINISHED`] の答え (一行が「番号\tコミット」) のうち、新しい二つ。比べる二つが揃わなければ無い。
#[must_use]
pub fn newest_two(answers: &str) -> Option<[(u64, &str); 2]> {
    let mut runs: Vec<(u64, &str)> = answers.lines().filter_map(|line| line.split_once('\t')).filter_map(|(id, sha)| Some((id.parse().ok()?, sha))).collect();
    runs.sort_unstable_by_key(|&(id, _)| std::cmp::Reverse(id));
    match runs[..] {
        [now, before, ..] => Some([now, before]),
        _ => None,
    }
}

/// 落ちたジョブ `job` の記録 `log` の赤。試験のジョブは落ちた試験の名前、ほかは (組の番号を除いた) ジョブの名前。
#[must_use]
pub fn items(job: &str, log: &str) -> BTreeSet<String> {
    let name = job.rsplit_once(" (").filter(|(_, share)| share.trim_end_matches(')').parse::<u32>().is_ok()).map_or(job, |(name, _)| name);
    let tests: BTreeSet<String> = if name == "test" { failed_tests(log).map(|test| format!("test: {} {}", test.binary, test.name)).collect() } else { BTreeSet::new() };
    if tests.is_empty() { BTreeSet::from([name.to_owned()]) } else { tests }
}

/// コミットの題 (一行に一つ) の終わりの `(#番号)` が指す PR。
fn merged(titles: &str) -> impl Iterator<Item = u64> + '_ {
    titles.lines().filter_map(|title| title.trim_end().strip_suffix(')')?.rsplit_once("(#")?.1.parse().ok())
}

/// `before` に無い `now` の赤を知らせる本文。増えていなければ無い。`at` はこの run の、`range` は前の run からの変更の URL、`titles` はその
/// コミットの題。PR の番号を本文に書くと、その PR に Issue への参照が付き、持ち主に届く。
#[must_use]
pub fn said(before: &BTreeSet<String>, now: &BTreeSet<String>, at: &str, range: &str, titles: &str) -> Option<String> {
    let new: Vec<String> = now.difference(before).map(|item| format!("- {item}")).collect();
    (!new.is_empty()).then(|| {
        let pulls: Vec<String> = merged(titles).map(|number| format!("#{number}")).collect();
        format!("全件の run {at} で、前の完走した run より増えた赤:\n\n{}\n\n起こした変更はこの範囲にある: {range}\n入った PR: {}\n持ち主は自分の PR の分を確かめ、直すならこの Issue に「直す: (名前かスレッドの題)」と書く。", new.join("\n"), pulls.join(" "))
    })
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
    fn the_two_newest_finished_runs_are_compared_however_many_runs_were_cancelled() {
        assert_eq!(newest_two("3\tc\n1\ta\n5\te\n2\tb"), Some([(5, "e"), (3, "c")]));
        assert_eq!(newest_two("3\tc"), None);
        assert!(FINISHED.iter().all(|query| !query.contains("status=completed")));
    }

    #[test]
    fn only_what_was_not_red_before_is_said() {
        let set = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<BTreeSet<_>>();
        assert_eq!(said(&set(&["a", "b"]), &set(&["a"]), "r", "c", ""), None);
        let body = said(&set(&["a"]), &set(&["a", "b"]), "r", "c", "user32: 消す (#12)\n番号の無い題\nCI: 直す (一) (#34)");
        assert_eq!(body.map(|body| (body.contains("- b"), body.contains("- a"), body.contains("入った PR: #12 #34\n"))), Some((true, false, true)));
    }
}

//! 証拠の表: Kani の証明の一覧 (docs/proofs.tsv) と、Windows 実機と比べるゲストの一覧。

use std::collections::BTreeSet;

use crate::{Repo, Report};

/// Kani の証明。
pub(crate) const PROOFS_RS: &str = "crates/sake-cpu/src/proofs.rs";
/// 証明の検証条件と範囲の表。
pub(crate) const PROOFS_TSV: &str = "docs/proofs.tsv";

/// 全ての証明が表にあり、表の全ての行が証明を指す。
pub(crate) fn proofs_listed(repo: &Repo, report: &mut Report) {
    let mut proofs = BTreeSet::new();
    let mut marked = false;
    for line in repo.text(PROOFS_RS).lines() {
        if line.trim() == "#[kani::proof]" {
            marked = true;
        } else if marked && let Some(rest) = line.strip_prefix("fn ") {
            proofs.insert(rest.split('(').next().unwrap_or("").to_owned());
            marked = false;
        }
    }
    let listed: BTreeSet<String> =
        repo.text(PROOFS_TSV).lines().filter(|line| !line.starts_with('#') && !line.is_empty()).map(|line| line.split('\t').next().unwrap_or("").to_owned()).collect();
    if proofs.is_empty() {
        report.add(PROOFS_RS, 1, "証明が一つも無い");
    }
    for name in proofs.difference(&listed) {
        report.add(PROOFS_TSV, 1, format!("証明 {name} の検証条件と範囲が無い"));
    }
    for name in listed.difference(&proofs) {
        report.add(PROOFS_TSV, 1, format!("{name} という証明は無い"));
    }
}

/// 全ての golden が Windows 実機の比較の一覧にある。
pub(crate) fn golden_on_windows(repo: &Repo, report: &mut Report) {
    const WINDOWS_SH: &str = "scripts/ci/windows.sh";
    if !repo.text(crate::rules::CI).contains(&format!("run: {WINDOWS_SH}")) {
        report.add(crate::rules::CI, 1, format!("CI の Windows のジョブが {WINDOWS_SH} を走らせていない"));
    }
    let listed: Vec<&str> = repo
        .text(WINDOWS_SH)
        .lines()
        .find_map(|line| line.strip_prefix("guests=("))
        .map(|list| list.trim_end_matches(')').split_whitespace().collect())
        .unwrap_or_default();
    let goldens: Vec<&str> = repo.under("guest/", ".golden").map(|(path, _)| path).collect();
    if goldens.is_empty() {
        report.add("guest", 1, "Windows 実機の出力 (*.golden) が一つも無い");
    }
    for golden in goldens {
        let name = golden.strip_prefix("guest/").and_then(|name| name.strip_suffix(".golden")).unwrap_or(golden);
        if !listed.contains(&name) {
            report.add(golden, 1, format!("{WINDOWS_SH} の guests=(...) に無く、実機の出力と比べていない"));
        }
    }
}

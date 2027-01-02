//! 証明が、状態の番号を並べて場合分けしない検査。
//!
//! Kani の組み立ては PR の試験が作らないので、状態を足すと並びの抜けが main の全件の試験で初めて出る
//! (`Status::PropertyNotFound` を足して sake-gdiplus の証明が通らなくなった)。

use crate::{Repo, Report};

/// 一つの行に並べる状態の番号の上限。
const MOST: usize = 2;

/// 証明の腕の型に `Status::` を三つ以上 `|` で並べない。
pub(crate) fn proof_status_lists(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/", "proofs.rs") {
        for (line, content) in crate::numbered(text) {
            let pattern = content.split("=>").next().unwrap_or_default();
            if content.contains("=>") && pattern.contains('|') && pattern.matches("Status::").count() > MOST {
                report.add(path, line, "状態の番号を並べて場合分けしない。受けた値を `==` で比べて、他はまとめて落とす");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    #[test]
    fn a_listed_status_arm_is_found() {
        let proofs = "fn f() {\n    match s {\n        Status::Ok | Status::Busy => {}\n        Status::A | Status::B | Status::C => {}\n    }\n}\n";
        assert_eq!(found("proof-status-lists", &[("crates/a/src/proofs.rs", proofs)]), ["crates/a/src/proofs.rs:4"]);
    }
}

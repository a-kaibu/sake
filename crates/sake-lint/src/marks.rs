//! 文書に書いた証拠の印 (`@test`・`@kani`) が、実在する試験と証明を指す (docs/contracts.md)。

use std::collections::BTreeSet;

use crate::{Repo, Report};

/// 試験の一覧。マクロが作る試験の名前はソースに無いので、ここで引く。
const TESTS: &str = "docs/tests.txt";

/// `@test(名前)` の名前は関数の名前、`@test(crate::binary module::name)` は試験の一覧の行。
pub(crate) fn evidence(repo: &Repo, report: &mut Report) {
    let listed: BTreeSet<&str> = repo.text(TESTS).lines().collect();
    let mut names: BTreeSet<&str> = listed.iter().filter_map(|line| line.rsplit([' ', ':']).next()).collect();
    for (_, text) in repo.rust() {
        names.extend(text.split("fn ").skip(1).filter_map(|rest| rest.split(['(', '<']).next()));
    }
    for (path, text) in repo.product() {
        for (line, doc) in crate::numbered(text).filter(|(_, line)| line.trim_start().starts_with("//")) {
            for mark in ["@test(", "@kani("] {
                for (name, _) in doc.split(mark).skip(1).filter_map(|rest| rest.split_once(')')) {
                    if !if name.contains(' ') { listed.contains(name) } else { names.contains(name) } {
                        report.add(path, line, format!("{mark}{name}): そういう試験・証明は無い"));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    #[test]
    fn marks_point_at_tests_and_proofs_that_exist() {
        let marked = "/// @test(real) @kani(gone)\n/// @test(a::b m::made) @test(a::b m::other)\n/// @test(made)\nfn f() {}\n";
        let files = [("crates/a/src/lib.rs", marked), ("crates/a/tests/b.rs", "#[test]\nfn real() {}\n"), ("docs/tests.txt", "a::b m::made\n")];
        assert_eq!(found("evidence-marks", &files), ["crates/a/src/lib.rs:1", "crates/a/src/lib.rs:2"]);
    }
}

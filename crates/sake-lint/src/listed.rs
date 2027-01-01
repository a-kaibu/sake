//! 並べた一覧の同じ行の重なり。衝突した一覧を両方の行を残して直すと、同じ行が二つになる。重なってもコンパイルは通る。

use std::collections::BTreeSet;

use crate::{Repo, Report, numbered};

/// x64 のゲストのソースの一覧。
const X64_SOURCES: [&str; 2] = ["crates/sake/tests/common/x64sources.rs", "crates/sake/tests/common/x64sources_shell.rs"];

/// [`X64_SOURCES`] の全ての一覧を通して、二つ目より後の `include_str!` の行。
pub(crate) fn listed_once(repo: &Repo, report: &mut Report) {
    let mut seen = BTreeSet::new();
    for list in X64_SOURCES {
        for (line, text) in numbered(repo.text(list)) {
            let entry = text.trim();
            if entry.starts_with("include_str!(") && !seen.insert(entry.to_owned()) {
                report.add(list, line, "同じソースを二度並べている。二つ目を消す");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    #[test]
    fn a_source_listed_twice_is_found() {
        let list = "const X64_SOURCES: &[&str] = &[\n    include_str!(\"a.c\"),\n    include_str!(\"b.c\"),\n    include_str!(\"a.c\"),\n];\n";
        let other = "const X64_SHELL_SOURCES: &[&str] = &[\n    include_str!(\"b.c\"),\n];\n";
        let files = [("crates/sake/tests/common/x64sources.rs", list), ("crates/sake/tests/common/x64sources_shell.rs", other)];
        assert_eq!(found("listed-once", &files), ["crates/sake/tests/common/x64sources.rs:4", "crates/sake/tests/common/x64sources_shell.rs:2"]);
    }
}

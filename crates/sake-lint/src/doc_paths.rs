//! 文書が名指すファイルは実在する (構造レビュー 86fb192 段階 5)。
//!
//! モジュールを移した後も文書が古い道 (`win/user/paint.rs`、`crates/sake-adapter` など) を指し続けると、
//! 読む人は無いファイルを探す。AGENTS.md と docs/ の文書の `crates/…` と、sake の互換層の中の道 `win/…`
//! (`crates/sake/src/win/…` の略) は、ファイルかディレクトリとしてリポジトリにある。他のリポジトリの道は
//! `<所有者>/<リポジトリ> の crates/…` と書く (照らさない)。

use crate::{Repo, Report, Rule};

/// 照らす文書のディレクトリ。
const DOCS: &str = "docs/";
/// docs/ の外で照らす文書。
const AGENTS: &str = "AGENTS.md";
/// 照らさない文書: 日付のあるレビューの記録 (その時点の道を書く) と、別のリポジトリ (masu) の棚卸し。
const RECORDS: [&str; 2] = ["docs/review-", "docs/masu-inventory.md"];
/// `win/…` の道の前に付けて読む所。
const WIN_ROOT: &str = "crates/sake/src/";

/// 道に使う文字か。
const fn path_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/')
}

/// 行の中の、`crates/` か `win/` で始まる道 (末尾の `.` は文の句点として除く)。他のリポジトリの道
/// (`<所有者>/<リポジトリ> の ` の後) と、`<名前>` のような置き換える部分を含む道は除く。
fn paths(line: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for (at, _) in line.char_indices() {
        let rest = &line[at..];
        if !(rest.starts_with("crates/") || rest.starts_with("win/")) {
            continue;
        }
        let before = &line[..at];
        if before.chars().next_back().is_some_and(path_char) || before.ends_with(" の ") && before.trim_end_matches(" の ").rsplit(' ').next().is_some_and(|word| word.contains('/')) {
            continue;
        }
        let end = rest.find(|c: char| !path_char(c)).unwrap_or(rest.len());
        if rest[end..].starts_with('<') {
            continue;
        }
        found.push(rest[..end].trim_end_matches(['.', '/']));
    }
    found
}

/// 道 `path` がファイルかディレクトリとしてあるか。
fn exists(repo: &Repo, path: &str) -> bool {
    repo.has(path) || repo.under(&format!("{path}/"), "").next().is_some()
}

/// 文書の道が実在する。
fn doc_paths(repo: &Repo, report: &mut Report) {
    let documents = repo.under(DOCS, ".md").chain(std::iter::once((AGENTS, repo.text(AGENTS))));
    for (document, text) in documents.filter(|(document, _)| !RECORDS.iter().any(|record| document.starts_with(record))) {
        for (at, line) in text.lines().enumerate() {
            for path in paths(line) {
                let full = if path.starts_with("win/") { format!("{WIN_ROOT}{path}") } else { path.to_owned() };
                if !exists(repo, &full) {
                    report.add(document, at.saturating_add(1), format!("{path} はリポジトリに無い (移した先の道に直す)"));
                }
            }
        }
    }
}

/// 規則 doc-paths と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "doc-paths",
    kind: crate::Kind::Structure,
    about: "AGENTS.md と docs/ の文書が名指す crates/… と win/… の道は実在する (移した後の古い道を残さない)",
    check: doc_paths,
    breaks: &[
        |repo| repo.append("docs/plan.md", "古い道 crates/sake/src/win/user/paint.rs を読む。"),
        |repo| repo.append("docs/perf.md", "互換層の win/gdi/draw.rs を読む。"),
        |repo| repo.append(AGENTS, "`crates/sake-adapter` を使う。"),
    ],
};

#[cfg(test)]
mod tests {
    use super::paths;

    #[test]
    fn document_paths_are_read_from_lines() {
        assert_eq!(paths("crates/sake/src/win/api.rs と win/user32/menu。"), ["crates/sake/src/win/api.rs", "win/user32/menu"]);
        assert_eq!(paths("komodaru/kome の crates/kome-contract が行う"), Vec::<&str>::new());
        assert_eq!(paths("guest/win/x と docs/perf-counts/<シナリオ>.tsv と crates/<名前>/"), Vec::<&str>::new());
        assert_eq!(paths("(crates/sake-cli)."), ["crates/sake-cli"]);
    }
}

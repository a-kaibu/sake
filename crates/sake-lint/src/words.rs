//! 書いて済ませないこと: 逃げの言葉のコメントと、試験を外す属性。

use crate::lints::rust_files;
use crate::{Repo, Report};

/// 逃げの言葉の表。
pub(crate) const WORDS: &str = "crates/sake-lint/src/escape-words.txt";

pub(crate) fn escape_words() -> impl Iterator<Item = &'static str> {
    include_str!("escape-words.txt").lines().filter(|line| !line.is_empty())
}

pub(crate) fn native_word() -> &'static str {
    escape_words().find(|word| !word.is_ascii()).unwrap_or("")
}

pub(crate) fn first_word() -> &'static str {
    escape_words().next().unwrap_or("")
}

/// ファイルのコメント部分を行ごとに返す。文書 (md) は全体をコメントとして扱う。
pub(crate) fn comments(path: &str, text: &str) -> Vec<(usize, String)> {
    let extension = path.rsplit('.').next().unwrap_or("");
    let (line_marks, block): (&[&str], Option<(&str, &str)>) = match extension {
        "rs" | "c" | "h" => (&["//"], Some(("/*", "*/"))),
        "toml" | "sh" | "yml" | "yaml" | "tsv" | "def" => (&["#"], None),
        "md" => (&[""], None),
        _ => (&[], None),
    };
    let mut out = Vec::new();
    let mut in_block = false;
    for (at, line) in text.lines().enumerate() {
        let number = at.saturating_add(1);
        if in_block {
            out.push((number, line.to_owned()));
            in_block = block.is_some_and(|(_, close)| !line.contains(close));
            continue;
        }
        if let Some(start) = line_marks.iter().filter_map(|mark| line.find(mark)).min() {
            out.push((number, line.get(start..).unwrap_or("").to_owned()));
        } else if let Some((open, close)) = block
            && let Some(start) = line.find(open)
        {
            let rest = line.get(start..).unwrap_or("");
            out.push((number, rest.to_owned()));
            in_block = !rest.contains(close);
        }
    }
    out
}

pub(crate) fn mentions(comment: &str, word: &str) -> bool {
    if !word.is_ascii() {
        return comment.contains(word);
    }
    let lower = comment.to_ascii_lowercase();
    lower.match_indices(word).any(|(at, _)| {
        let before = lower.get(..at).and_then(|head| head.chars().last());
        let after = lower.get(at.saturating_add(word.len())..).and_then(|tail| tail.chars().next());
        !before.is_some_and(|c| c.is_ascii_alphanumeric()) && !after.is_some_and(|c| c.is_ascii_alphanumeric())
    })
}

pub(crate) fn escape_comments(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("", "") {
        if path == WORDS || path == "Cargo.lock" || path.starts_with("checks/x86-oracle/Cargo.lock") {
            continue;
        }
        for (line, comment) in comments(path, text) {
            for word in escape_words() {
                if mentions(&comment, word) {
                    report.add(path, line, format!("コメントの「{word}」: 書いて済ませず、正しい動作を最後まで実装する"));
                }
            }
        }
    }
}

/// 試験を外す属性の名前 (この規則のファイル自身に、その属性の形を書かないために組み立てる)。
pub(crate) fn skip_word() -> String {
    ["ig", "nore"].concat()
}

pub(crate) fn no_skipped_tests(repo: &Repo, report: &mut Report) {
    let word = format!("#[{}", skip_word());
    for (path, text) in rust_files(repo) {
        for (at, line) in text.lines().enumerate() {
            if line.contains(word.as_str()) {
                report.add(path, at.saturating_add(1), "試験を外さない。直すか、試験の前提を直す");
            }
        }
    }
}

/// 規則 no-skipped-tests と、それが検出しなければならない壊し方。
pub(crate) const NO_SKIPPED_TESTS: crate::Rule = crate::Rule {
    id: "no-skipped-tests", kind: crate::Kind::Structure,
    about: "試験を外す属性を書かない (走らない試験は合格に混ざる)",
    check: no_skipped_tests,
    breaks: &[|repo| repo.append("crates/sake/tests/headless.rs", &format!("#[test]\n#[{}]\nfn later() {{}}", skip_word()))],
};

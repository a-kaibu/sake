//! 書いて済ませないこと: 逃げの言葉のコメントと、試験を外す属性。

use crate::{Repo, Report};

/// 逃げの言葉の表。
const WORDS: &str = "crates/sake-lint/src/escape-words.txt";

/// 逃げの言葉。
fn escape_words() -> impl Iterator<Item = &'static str> {
    include_str!("escape-words.txt").lines().filter(|line| !line.is_empty())
}

/// ファイルのコメント部分を行ごとに返す。文書 (md) は全体をコメントとして扱う。
fn comments(path: &str, text: &str) -> Vec<(usize, String)> {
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

/// 注釈 `comment` が語 `word` を含むか。英字の語は、前後が英数字でない所だけ。
fn mentions(comment: &str, word: &str) -> bool {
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

/// コメントに逃げの言葉が無い。
pub(crate) fn escape_comments(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("", "") {
        if path == WORDS || path.ends_with("Cargo.lock") {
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
fn skip_word() -> String {
    ["ig", "nore"].concat()
}

/// 試験を外す属性が無い。
pub(crate) fn no_skipped_tests(repo: &Repo, report: &mut Report) {
    let word = format!("#[{}", skip_word());
    for (path, text) in repo.rust() {
        for (at, line) in text.lines().enumerate() {
            if line.contains(word.as_str()) {
                report.add(path, at.saturating_add(1), "試験を外さない。直すか、試験の前提を直す");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{escape_words, skip_word};
    use crate::tests::found;

    #[test]
    fn every_word_is_found_in_the_comments_of_every_kind_of_file() {
        for word in escape_words() {
            let slash = format!("let a = \"{word}\";\n/* a\n{word} */\n// {word}\n");
            let hash = format!("a = 1 # {word}\n");
            assert_eq!(found("escape-comments", &[("a.rs", &slash), ("b.toml", &hash), ("c.md", word), ("d.txt", word)]), ["a.rs:3", "a.rs:4", "b.toml:1", "c.md:1"], "{word}");
        }
        for word in escape_words().filter(|word| word.is_ascii()) {
            assert_eq!(found("escape-comments", &[("a.rs", &format!("// x{word}x"))]), [""; 0], "{word}");
        }
    }

    #[test]
    fn a_test_taken_out_by_an_attribute_is_found() {
        assert_eq!(found("no-skipped-tests", &[("crates/a/tests/b.rs", &format!("#[test]\n#[{} = \"slow\"]\nfn c() {{}}\n", skip_word()))]), ["crates/a/tests/b.rs:2"]);
    }
}

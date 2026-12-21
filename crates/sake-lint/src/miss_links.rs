//! 規則 `miss-keeps-links`: 置き場に無い入口で、つないだブロックのつなぎを外さない (レビュー 4db864a F06)。
//!
//! つなぎは置いてあるブロックの間にだけある。初めて入る番地 (翻訳していない・冷たい入口) で `remove` が
//! 先につなぎを全て外すと、新しい番地に届くたびにつないだブロックをつなぎ直す (自分を書き換えたブロックを
//! 捨てるときと、新しい番地に届いたときを区別しない)。ここは統括の `remove`・`discard` が、ブロックを置いて
//! いるか (`self.blocks.contains_key(`) を確かめてから `self.unlink();` を呼ぶことを確かめる。

use crate::{Repo, Report, Rule};

/// 実行の統括。
const DISPATCH: &str = "crates/sake-wasm/src/dispatch.rs";
/// ブロックを捨てる関数。
const DROPPERS: [&str; 2] = ["fn remove(", "fn discard("];

/// 行 `start` で始まる impl の中の関数の本体 (字下げ 4 の `}` の手前まで)。
pub(crate) fn method_body<'a>(lines: &'a [&'a str], start: usize) -> &'a [&'a str] {
    let body = lines.get(start..).unwrap_or_default();
    let end = body.iter().position(|line| *line == "    }").unwrap_or(body.len());
    body.get(..end).unwrap_or_default()
}

/// `lines` の中の `needle` を含む行で始まる関数の、始まりの行の位置と本体。無ければ `path` に違反を書く
/// (`what` は関数の役目: 名前を変えたら規則も直す)。
pub(crate) fn find_method<'a>(lines: &'a [&'a str], path: &str, needle: &str, what: &str, report: &mut Report) -> Option<(usize, &'a [&'a str])> {
    let Some(start) = lines.iter().position(|line| line.contains(needle)) else {
        report.add(path, 1, format!("{needle} が無い ({what}の名前を変えたら、この規則も直す)"));
        return None;
    };
    Some((start, method_body(lines, start)))
}

/// 捨てる関数は、置いていることを確かめてからつなぎを外す。
fn miss_keeps_links(repo: &Repo, report: &mut Report) {
    let lines: Vec<&str> = repo.text(DISPATCH).lines().collect();
    for dropper in DROPPERS {
        let Some((start, body)) = find_method(&lines, DISPATCH, dropper, "ブロックを捨てる関数", report) else { continue };
        let checked = body.iter().position(|line| line.contains("self.blocks.contains_key("));
        let unlinks = body.iter().position(|line| line.contains("self.unlink();"));
        if let Some(unlink) = unlinks
            && checked.is_none_or(|checked| checked >= unlink)
        {
            report.add(DISPATCH, start.saturating_add(unlink).saturating_add(1), format!("{dropper}..) が、ブロックを置いているか確かめずにつなぎを外す (初めての番地でつないだブロックをつなぎ直す)"));
        }
    }
}

/// 規則 miss-keeps-links と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "miss-keeps-links",
    kind: crate::Kind::Structure,
    about: "統括がブロックを捨てる関数 (remove・discard) は、置いていることを確かめてからつなぎを外す (置き場に無い入口でつなぎを外さない)",
    check: miss_keeps_links,
    breaks: &[
        |repo| repo.edit(DISPATCH, |text| text.replacen("        if !self.blocks.contains_key(&start) {\n            return;\n        }\n", "", 1)),
        |repo| repo.edit(DISPATCH, |text| text.replacen("        if !self.blocks.contains_key(&eip) {\n            return;\n        }\n", "", 1)),
    ],
};

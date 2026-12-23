//! 規則 `checkout-bytes`: どの OS でも、リポジトリのバイトのまま取り出す。
//!
//! Windows の git は、属性の無いファイルの LF を CRLF に変えて取り出す。x64 の型の表 (`include_str!` で埋め込む) の各行の終わりに
//! CR が残って行を読めず、Windows で作った sake だけが x64 のプログラムを始められなかった。読む側が一つずつ CR を捨てる代わりに、
//! 取り出し方を一つにする。

use crate::{Repo, Report, Rule};

/// 取り出し方を決めるファイル。
const ATTRIBUTES: &str = ".gitattributes";

/// 全てのファイルを変えずに取り出す行。
const AS_IS: &str = "* -text";

/// 属性 `word` が、改行を変える取り出し方か。
fn converts(word: &str) -> bool {
    let name = word.split('=').next().unwrap_or(word).trim_start_matches('!');
    ["text", "eol", "crlf"].contains(&name)
}

/// 規則の検査。
fn as_is(repo: &Repo, report: &mut Report) {
    let lines = || repo.text(ATTRIBUTES).lines().enumerate().filter(|(_, line)| !line.trim().is_empty() && !line.starts_with('#'));
    if lines().next().is_none_or(|(_, line)| line != AS_IS) {
        report.add(ATTRIBUTES, 1, format!("最初の行を `{AS_IS}` にする (Windows の git が改行を CRLF に変えて取り出す)"));
    }
    for (at, line) in lines().filter(|(_, line)| line.split_whitespace().skip(1).any(converts)) {
        report.add(ATTRIBUTES, at.saturating_add(1), format!("{line}: 改行を変えて取り出す属性を付けない"));
    }
}

/// 規則 checkout-bytes と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "checkout-bytes",
    kind: crate::Kind::Structure,
    about: ".gitattributes は全てのファイルを `* -text` で変えずに取り出す (Windows で CRLF になった表を埋め込まない)",
    check: as_is,
    breaks: &[
        |repo| repo.remove(".gitattributes"),
        |repo| repo.edit(".gitattributes", |text| text.replace("* -text", "*.golden -text")),
        |repo| repo.append(".gitattributes", "*.tsv text=auto"),
        |repo| repo.append(".gitattributes", "*.c eol=crlf"),
        |repo| repo.append(".gitattributes", "*.txt !text"),
    ],
};

//! Rust のソースの行を数える。

use std::collections::BTreeSet;

use proc_macro2::{Delimiter, LexError, TokenStream, TokenTree};

/// 製品のコードの行の数: 空行・コメント・文書コメントと、`#[cfg(test)]`・`#[cfg(kani)]`・`#[test]` の付いた項目を除いた、字句のある行の数。
///
/// # Errors
/// Rust の字句に分けられないとき。
pub fn product(source: &str) -> Result<usize, LexError> {
    let stream: TokenStream = source.parse()?;
    let mut found = BTreeSet::new();
    walk(stream, &mut found);
    Ok(found.len())
}

/// 属性の中身が、製品に入らないもの (文書コメント) か、次の項目を製品から外すもの (試験と証明) か。
enum Attribute {
    Document,
    Test,
    Other,
}

fn attribute(inside: TokenStream) -> Attribute {
    let words: Vec<String> = inside.into_iter().map(|tree| tree.to_string()).collect();
    match words.first().map(String::as_str) {
        Some("doc") => Attribute::Document,
        Some("test") => Attribute::Test,
        Some("cfg") => match words.get(1) {
            Some(condition) if condition == "(test)" || condition == "(kani)" => Attribute::Test,
            Some(_) | None => Attribute::Other,
        },
        Some(_) | None => Attribute::Other,
    }
}

fn mark(tree: &TokenTree, found: &mut BTreeSet<usize>) {
    found.insert(tree.span().start().line);
    found.insert(tree.span().end().line);
}

fn walk(stream: TokenStream, found: &mut BTreeSet<usize>) {
    let mut trees = stream.into_iter().peekable();
    // 次の項目を飛ばすか。
    let mut skipping = false;
    while let Some(tree) = trees.next() {
        if let TokenTree::Punct(sharp) = &tree
            && sharp.as_char() == '#'
        {
            // 内側の属性 `#![..]` の `!` は飛ばして読む。
            trees.next_if(|next| matches!(next, TokenTree::Punct(bang) if bang.as_char() == '!'));
            if let Some(TokenTree::Group(group)) = trees.next_if(|next| matches!(next, TokenTree::Group(group) if group.delimiter() == Delimiter::Bracket)) {
                match attribute(group.stream()) {
                    Attribute::Test => skipping = true,
                    Attribute::Other if !skipping => {
                        mark(&tree, found);
                        mark(&TokenTree::Group(group), found);
                    }
                    Attribute::Document | Attribute::Other => {}
                }
                continue;
            }
        }
        if skipping {
            // 項目は `;` か波括弧の本体で終わる。
            skipping = !matches!(&tree, TokenTree::Punct(end) if end.as_char() == ';') && !matches!(&tree, TokenTree::Group(body) if body.delimiter() == Delimiter::Brace);
            continue;
        }
        match tree {
            TokenTree::Group(group) => {
                found.insert(group.span_open().start().line);
                found.insert(group.span_close().start().line);
                walk(group.stream(), found);
            }
            other @ (TokenTree::Ident(_) | TokenTree::Punct(_) | TokenTree::Literal(_)) => mark(&other, found),
        }
    }
}

/// ファイルを長いと数える行の数 (こた 2026-12-27「1ファイル300行ぐらい」)。
pub const LONG: usize = 300;

/// `cases!` に宣言した、扱わない使い方の列挙子の数。
#[must_use]
pub fn refusal_kinds(source: &str) -> usize {
    let mut inside = false;
    let mut kinds: usize = 0;
    for line in source.lines() {
        let text = line.trim();
        if text.ends_with("cases! {") && !text.starts_with("//") {
            inside = true;
        } else if inside && line.starts_with('}') {
            inside = false;
        } else if inside && text.split_once(" = \"").is_some_and(|(name, _)| name.chars().all(|letter| letter.is_ascii_alphanumeric())) {
            kinds = kinds.saturating_add(1);
        }
    }
    kinds
}

/// 扱わない使い方で止める呼び出し (`unsupported(`) の数。宣言の行とコメントは数えない。
#[must_use]
pub fn refusing_places(source: &str) -> usize {
    source
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("//") && !line.contains("fn unsupported("))
        .map(|line| line.match_indices("unsupported(").count())
        .fold(0, usize::saturating_add)
}

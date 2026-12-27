//! 字句の列から読む事実。

use std::str::FromStr;

use proc_macro2::{Delimiter, TokenStream, TokenTree};

use super::Fallback;
use crate::Report;

/// 理由を書かずに代わりの値を選ぶ、標準のメソッド。
const UNEXPLAINED: [&str; 5] = ["unwrap_or", "unwrap_or_default", "unwrap_or_else", "map_or", "map_or_else"];

/// 値が無いときの代わりの値を選ぶ呼び出し。マクロの中と、関数として渡したもの (`Option::unwrap_or`) も見る。
/// `#[cfg(test)]` の付いた mod の中は見ない。
pub(super) fn fallbacks(stream: TokenStream, out: &mut Vec<(usize, Fallback)>) {
    let trees: Vec<TokenTree> = stream.into_iter().collect();
    let texts: Vec<String> = trees.iter().map(|tree| if matches!(tree, TokenTree::Group(_)) { String::new() } else { tree.to_string() }).collect();
    let ends = |at: usize, wanted: &[&str]| texts.get(..at).is_some_and(|before| before.ends_with(&wanted.iter().map(|&text| text.to_owned()).collect::<Vec<_>>()));
    for (at, tree) in trees.iter().enumerate() {
        match tree {
            TokenTree::Group(group) => {
                let line = group.span_open().start().line;
                match group.stream().into_iter().next() {
                    Some(TokenTree::Literal(name)) if ends(at, &["Absent", ":", ":", "Windows"]) => {
                        out.push((line, Fallback::Golden(name.to_string().trim_matches('"').to_owned())));
                    }
                    Some(_) | None => {}
                }
                if !in_test_mod(&trees, at) {
                    fallbacks(group.stream(), out);
                }
            }
            TokenTree::Ident(name) => {
                let line = name.span().start().line;
                let called = ends(at, &["."]) || ends(at, &[":", ":"]);
                if called && UNEXPLAINED.iter().any(|method| name == method) {
                    out.push((line, Fallback::Unexplained(name.to_string())));
                }
                if ["absent", "absent_default", "absent_with"].iter().any(|method| name == method) && ends(at, &[".", "ok", "", "."]) {
                    out.push((line, Fallback::Dropped));
                }
            }
            TokenTree::Punct(_) | TokenTree::Literal(_) => {}
        }
    }
}

/// `trees` の `at` 番目の括弧が、`#[cfg(test)] mod NAME { .. }` の中身か。
fn in_test_mod(trees: &[TokenTree], at: usize) -> bool {
    match trees.get(at.saturating_sub(4)..at) {
        Some([TokenTree::Punct(hash), TokenTree::Group(attribute), TokenTree::Ident(keyword), TokenTree::Ident(_)]) => {
            hash.as_char() == '#' && keyword == "mod" && attribute.stream().to_string().replace(' ', "") == "cfg(test)"
        }
        Some(_) | None => false,
    }
}

/// `text` の字句の列。読めなければ報告して `None`。
pub(crate) fn tokens(path: &str, text: &str, report: &mut Report) -> Option<TokenStream> {
    match TokenStream::from_str(text) {
        Ok(stream) => Some(stream),
        Err(error) => {
            report.add(path, error.span().start().line, format!("字句に読めない: {error}"));
            None
        }
    }
}

/// lint を黙らせる属性 (`#[allow(..)]`・`#![expect(..)]`・`#[cfg_attr(.., allow(..))]`) の行。
/// マクロの中の属性も見る。
pub(crate) fn silencing_attributes(stream: TokenStream, out: &mut Vec<usize>) {
    let trees: Vec<TokenTree> = stream.into_iter().collect();
    for (at, tree) in trees.iter().enumerate() {
        match tree {
            TokenTree::Punct(punct) if punct.as_char() == '#' => {
                let next = trees.get(at.saturating_add(1));
                let body = match next {
                    Some(TokenTree::Punct(bang)) if bang.as_char() == '!' => trees.get(at.saturating_add(2)),
                    Some(_) | None => next,
                };
                if let Some(TokenTree::Group(group)) = body
                    && group.delimiter() == Delimiter::Bracket
                    && silences(group.stream())
                {
                    out.push(punct.span().start().line);
                }
            }
            TokenTree::Group(group) => silencing_attributes(group.stream(), out),
            TokenTree::Punct(_) | TokenTree::Ident(_) | TokenTree::Literal(_) => {}
        }
    }
}

/// 属性の中身が lint を黙らせるか。`cfg_attr` は、条件の後の属性のどれかが黙らせれば黙らせる。
fn silences(stream: TokenStream) -> bool {
    let trees: Vec<TokenTree> = stream.into_iter().collect();
    match trees.first() {
        Some(TokenTree::Ident(ident)) if ident == "allow" || ident == "expect" => true,
        Some(TokenTree::Ident(ident)) if ident == "cfg_attr" => match trees.get(1) {
            Some(TokenTree::Group(group)) => {
                let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                inner.split(|tree| matches!(tree, TokenTree::Punct(punct) if punct.as_char() == ',')).skip(1).any(|part| silences(part.iter().cloned().collect()))
            }
            Some(_) | None => false,
        },
        Some(_) | None => false,
    }
}

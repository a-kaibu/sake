//! ベクトルの比較の組み込み関数。答えは同じ長さの `bvec` か、`any` と `all` の一つの `bool`。

use crate::Refused;
use crate::kind::Kind;
use crate::prelude;
use crate::tree::{Expr, Node};

/// 比べる関数の名前と演算。大小は数だけ、`equal` と `notEqual` は `bvec` も比べる。
pub(crate) const COMPARISONS: [(&str, &str); 6] =
    [("lessThan", "<"), ("lessThanEqual", "<="), ("greaterThan", ">"), ("greaterThanEqual", ">="), ("equal", "=="), ("notEqual", "!=")];

/// 成分の型が `base` のベクトルを、関数 `name` が受けるか。
pub(crate) fn compares(name: &str, base: Kind) -> bool {
    base != Kind::Bool || matches!(name, "equal" | "notEqual")
}

/// `name` はベクトルの比較の関数か。
pub(crate) fn is_relational(name: &[u8]) -> bool {
    matches!(name, b"any" | b"all" | b"not") || COMPARISONS.iter().any(|(called, _)| called.as_bytes() == name)
}

/// ベクトルの比較の関数の呼び出しの式。
///
/// # Errors
///
/// 引数の型が合わなければ [`Refused::Invalid`]。
pub(crate) fn call(name: &[u8], parts: Vec<Expr>) -> Result<Expr, Refused> {
    let first = parts.first().map(|part| part.kind).ok_or(Refused::Invalid)?;
    if !first.is_vector() || parts.iter().any(|part| part.kind != first) {
        return Err(Refused::Invalid);
    }
    let count = parts.len();
    let boolean = first.base() == Kind::Bool;
    match name {
        b"any" | b"all" if count == 1 && boolean => {
            let called = if name == b"any" { "any" } else { "all" };
            Ok(Expr { node: Node::Call(called.to_owned(), parts), kind: Kind::Bool })
        }
        b"not" if count == 1 && boolean => {
            let value = parts.into_iter().next().ok_or(Refused::Invalid)?;
            Ok(Expr { node: Node::Not(Box::new(value)), kind: first })
        }
        _ => {
            let (called, _) = COMPARISONS.iter().find(|(called, _)| called.as_bytes() == name).ok_or(Refused::Invalid)?;
            if count != 2 || !compares(called, first.base()) {
                return Err(Refused::Invalid);
            }
            let kind = Kind::sized(Kind::Bool, usize::from(first.components())).ok_or(Refused::Invalid)?;
            Ok(Expr { node: Node::Call(prelude::compared(called, first), parts), kind })
        }
    }
}

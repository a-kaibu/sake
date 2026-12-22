//! 切れ端の型紙で Flux が止まる形。シェーダーの前処理 (D3DPreprocess) を足したときに見つけた。
//!
//! - 長さの決まらない型紙 (`..`) の中で列挙子を分ける (`while let [.., Symbol::Single(one), Symbol::Value(value)] = ..`):
//!   flux-refineck の fold_unfold.rs が「invalid downcast」で止まった (前処理の式の積み)。`last_chunk` で値を取り出し、組の型紙で
//!   分ける。
//! - 範囲の `get` の答えを、長さの決まらない型紙で分ける (`match bytes.get(at..) { Some([b':', next, ..]) => .. }`): 同じく
//!   type_env.rs が「unexpected type with free vars」で止まった (字句の切り出し)。`starts_with` か位置で読む。

use syn::visit::Visit;
use syn::{Expr, ExprMatch, Pat, PatSlice};

use crate::Report;

const VARIANTS: &str = "長さの決まらない切れ端の型紙の中で列挙子を分けると Flux が ICE で止まる (invalid downcast。last_chunk で取り出し、組の型紙で分ける)";
const RANGED: &str = "範囲の get の答えを長さの決まらない型紙で分けると Flux が ICE で止まる (unexpected type with free vars。starts_with か位置で読む)";

/// `path` の `text` に、この節の形があれば報告する。
pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    if !text.contains(", ..]") && !text.contains("[..") {
        return;
    }
    let Ok(file) = report.parsed(text) else { return };
    let mut found = Slices::default();
    found.visit_file(&file);
    for (line, why) in found.0 {
        report.add(path, line, why);
    }
}

/// 止まる型紙の行と、その理由。
#[derive(Default)]
struct Slices(Vec<(usize, &'static str)>);

/// 長さの決まらない型紙か。
fn open(slice: &PatSlice) -> bool {
    slice.elems.iter().any(|elem| matches!(elem, Pat::Rest(_)))
}

/// 中身のある列挙子 (`列挙::列挙子(..)`) の型紙か。
fn variant(pat: &Pat) -> bool {
    matches!(pat, Pat::TupleStruct(inner) if inner.path.segments.len() > 1)
}

/// `Some([.., ..])` の型紙 (`|` で並べたものも) か。
fn ranged(pat: &Pat) -> bool {
    match pat {
        Pat::Or(either) => either.cases.iter().any(ranged),
        Pat::TupleStruct(inner) if inner.path.is_ident("Some") => inner.elems.iter().any(|elem| match elem {
            Pat::Or(either) => either.cases.iter().any(|case| matches!(case, Pat::Slice(slice) if open(slice))),
            Pat::Slice(slice) => open(slice),
            _ => false,
        }),
        _ => false,
    }
}

impl<'ast> Visit<'ast> for Slices {
    fn visit_pat_slice(&mut self, node: &'ast PatSlice) {
        if open(node) && node.elems.iter().any(variant) {
            self.0.push((node.bracket_token.span.open().start().line, VARIANTS));
        }
        syn::visit::visit_pat_slice(self, node);
    }

    fn visit_expr_match(&mut self, node: &'ast ExprMatch) {
        if let Expr::MethodCall(call) = &*node.expr
            && call.method == "get"
            && matches!(call.args.first(), Some(Expr::Range(_)))
        {
            for arm in node.arms.iter().filter(|arm| ranged(&arm.pat)) {
                self.0.push((arm.fat_arrow_token.spans.first().map_or(0, |span| span.start().line), RANGED));
            }
        }
        syn::visit::visit_expr_match(self, node);
    }
}

const STACKED: &str = "
fn broken(stack: &[Symbol]) -> u32 {
    if let [.., Symbol::Question, Symbol::Value(value)] = *stack { value } else { 0 }
}
";

const SUFFIXED: &str = "
fn broken(bytes: &[u8], at: usize) -> usize {
    match bytes.get(at..) {
        Some([b'u', b'l', ..] | [b'l', b'u', ..]) => 2,
        _ => 0,
    }
}
";

/// 自己試験: 積んだ記号の上を、列挙子の型紙で分ける。
pub(super) fn stacked(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/d3dcompiler/preprocess/condition.rs", STACKED);
}

/// 自己試験: 数の後ろの字を、範囲の get と型紙で分ける。
pub(super) fn suffixed(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/d3dcompiler/preprocess/scan.rs", SUFFIXED);
}

#[cfg(test)]
mod tests {
    use super::{STACKED, SUFFIXED, check};
    use crate::Report;

    /// 止まるのは、長さの決まらない型紙で列挙子を分けるときと、範囲の get の答えを分けるときだけ。
    #[test]
    fn only_open_patterns_are_found() {
        let count = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", text, &mut report);
            report.findings.len()
        };
        assert_eq!((count(STACKED), count(SUFFIXED)), (1, 1));
        assert_eq!(count(&STACKED.replace("[.., Symbol::Question, ", "[")), 0);
        assert_eq!(count(&STACKED.replace("Symbol::Value(value)", "value")), 0);
        assert_eq!(count(&SUFFIXED.replace(".get(at..)", ".get(at)")), 0);
        assert_eq!(count(&SUFFIXED.replace(", ..]", "]")), 0);
    }
}

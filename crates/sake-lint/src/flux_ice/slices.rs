//! Flux が切れ端の型紙で止まる形: 組にまとめた `if let` の中で、`Some` の中身の切れ端の要素を名前で受ける。

use syn::visit::Visit;
use syn::{ExprLet, Pat};

use crate::Report;

const WHY: &str = "組にまとめた if let の中で `Some([_, x])` と切れ端の要素を名前で受けると Flux が ICE で止まる (type_env.rs の unexpected type with free vars。get(i) で要素を一つ取り出す)";

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    if !text.contains("Some([") {
        return;
    }
    let Ok(file) = report.parsed(text) else { return };
    let mut found = Parted(Vec::new());
    found.visit_file(&file);
    for line in found.0 {
        report.add(path, line, WHY);
    }
}

/// 切れ端の要素を分ける `if let` の行。
struct Parted(Vec<usize>);

impl<'ast> Visit<'ast> for Parted {
    fn visit_expr_let(&mut self, node: &'ast ExprLet) {
        if let Pat::Tuple(tuple) = &*node.pat
            && tuple.elems.iter().any(names_element)
        {
            self.0.push(node.let_token.span.start().line);
        }
        syn::visit::visit_expr_let(self, node);
    }
}

/// 型紙が `Some([.., 名前, ..])` か。
fn names_element(pat: &Pat) -> bool {
    let Pat::TupleStruct(some) = pat else { return false };
    some.path.is_ident("Some") && some.elems.iter().any(|inner| matches!(inner, Pat::Slice(slice) if slice.elems.iter().any(|elem| matches!(elem, Pat::Ident(_)))))
}

/// 自己試験: UUID の文字列を写す所で、隣り合う二つの字の後ろを切れ端の型紙で受ける。
pub(super) fn paired(repo: &mut crate::Repo) {
    repo.edit("crates/sake/src/win/ole32/guidtext.rs", |text| {
        text.replacen("Some(unit)) = (text.get_mut(at), braced.get(at.saturating_add(1)))", "Some([_, unit])) = (text.get_mut(at), braced.get(at..at.saturating_add(2)))", 1)
    });
}

/// 自己試験: UUID の文字列を波括弧の中へ、`..=` の範囲の get_mut で写す。
pub(super) fn inclusive_mut(repo: &mut crate::Repo) {
    repo.edit("crates/sake/src/win/ole32/guidtext.rs", |text| {
        text.replacen("    for (slot, unit) in units.iter_mut().skip(1).zip(text) {", "    units.get_mut(1..=PLAIN_LEN)?.copy_from_slice(text);\n    for (slot, unit) in units.iter_mut().skip(1).zip(text) {", 1)
    });
}

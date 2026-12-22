//! Flux が切れ端の型紙で止まる形: 組にまとめた `if let` の中で、`Some` の中身の切れ端の要素を名前で受けるものと、
//! 切れ端の型紙の要素の組の中で列挙子の中身を分ける match。

use syn::visit::Visit;
use syn::{ExprLet, ExprMatch, Pat};

use crate::Report;

const WHY: &str = "組にまとめた if let の中で `Some([_, x])` と切れ端の要素を名前で受けると Flux が ICE で止まる (type_env.rs の unexpected type with free vars。get(i) で要素を一つ取り出す)";

const VARIANT_WHY: &str = "切れ端の型紙の要素の組の中で列挙子の中身を分けると Flux が ICE で止まる (fold_unfold.rs の invalid downcast。切れ端を作る前の値で分ける)";

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    if !text.contains("Some([") && !text.contains("[(") {
        return;
    }
    let Ok(file) = report.parsed(text) else { return };
    let mut found = Parted(Vec::new());
    found.visit_file(&file);
    for (line, why) in found.0 {
        report.add(path, line, why);
    }
}

/// 切れ端の要素を分ける `if let` と match の、行と理由。
struct Parted(Vec<(usize, &'static str)>);

impl<'ast> Visit<'ast> for Parted {
    fn visit_expr_let(&mut self, node: &'ast ExprLet) {
        if let Pat::Tuple(tuple) = &*node.pat
            && tuple.elems.iter().any(names_element)
        {
            self.0.push((node.let_token.span.start().line, WHY));
        }
        syn::visit::visit_expr_let(self, node);
    }

    fn visit_expr_match(&mut self, node: &'ast ExprMatch) {
        if parted_in_slice(node) {
            self.0.push((node.match_token.span.start().line, VARIANT_WHY));
        }
        syn::visit::visit_expr_match(self, node);
    }
}

// match attempts(flags) { [(_, Attempt::Base64(requested))] => .., tries => tries }
// (Base64 の字の選び方、crypt32/decode.rs)
fn parted_in_slice(node: &ExprMatch) -> bool {
    node.arms.iter().any(|arm| {
        let Pat::Slice(slice) = &arm.pat else { return false };
        slice.elems.iter().any(|elem| {
            let Pat::Tuple(tuple) = elem else { return false };
            tuple.elems.iter().any(|part| matches!(part, Pat::TupleStruct(part) if part.path.segments.len() == 2 && !part.elems.is_empty()))
        })
    })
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

const SLICED_VARIANT: &str = "
fn sample(flags: u32) -> u32 {
    match attempts(flags, None) {
        [(_, Attempt::Base64(requested))] => chosen(*requested),
        _ => 0,
    }
}
";

pub(super) fn sliced_variant(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/crypt32/decode.rs", SLICED_VARIANT);
}

#[cfg(test)]
mod tests {
    use super::{SLICED_VARIANT, check};
    use crate::Report;

    #[test]
    fn a_variant_is_found_only_inside_a_slice_pattern() {
        let count = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", text, &mut report);
            report.findings.len()
        };
        assert_eq!(count(SLICED_VARIANT), 1);
        assert_eq!(count(&SLICED_VARIANT.replace("Attempt::Base64(requested)", "requested")), 0);
    }
}

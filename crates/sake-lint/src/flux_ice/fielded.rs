//! 列挙子の中の構造体の欄をさらに列挙子で分ける腕と、条件付きの腕を並べる形。place_ty.rs の「index out of bounds」で止まる。

use syn::visit::Visit;
use syn::{ExprMatch, Pat, Path};

use crate::Report;

const FIELDED: &str = "列挙子の中の構造体の欄をさらに列挙子で分ける型紙 (`E::V(T { field: F::W { .. }, .. })`) と条件付きの腕を一つの match に並べると Flux が止まる (place_ty.rs の index out of bounds。欄の判定を別の関数にして match の前の if で分ける)";

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    if !text.lines().any(|line| line.contains(" if ") && line.contains(" => ")) {
        return;
    }
    if let Ok(file) = report.parsed(text) {
        Fielded { path, report }.visit_file(&file);
    }
}

struct Fielded<'a> {
    path: &'a str,
    report: &'a mut Report,
}

impl<'ast> Visit<'ast> for Fielded<'_> {
    fn visit_expr_match(&mut self, node: &'ast ExprMatch) {
        if nested_beside_guard(node) {
            self.report.add(self.path, node.match_token.span.start().line, FIELDED);
        }
        syn::visit::visit_expr_match(self, node);
    }
}

/// match &object.kind { Kind::Device(device) if .. => .., Kind::Surface(Surface { chain: Chain::Back { .. }, .. }) => .., .. }
/// (連鎖の裏の面の Release、ddraw/api.rs の drop_ref)
fn nested_beside_guard(node: &ExprMatch) -> bool {
    node.arms.iter().any(|arm| arm.guard.is_some()) && node.arms.iter().any(|arm| parts_inner_field(&arm.pat))
}

/// 列挙子の中の構造体の型紙が、欄をさらに列挙子で分けるか。
fn parts_inner_field(pat: &Pat) -> bool {
    let Pat::TupleStruct(outer) = pat else { return false };
    let two_step = |path: &Path| path.segments.len() == 2;
    two_step(&outer.path)
        && outer.elems.iter().any(|elem| {
            let Pat::Struct(inner) = elem else { return false };
            inner.fields.iter().any(|field| {
                matches!(&*field.pat, Pat::Struct(variant) if two_step(&variant.path)) || matches!(&*field.pat, Pat::TupleStruct(variant) if two_step(&variant.path))
            })
        })
}

const NESTED_FIELD: &str = "
fn sample(kind: &Kind) -> u32 {
    match kind {
        Kind::Device(device) if device.children > 0 => 1,
        Kind::Surface(Surface { chain: Chain::Back { .. }, .. }) => 2,
        Kind::Device(_) | Kind::Surface(_) => 3,
    }
}
";

pub(super) fn nested_field(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/ddraw/api.rs", NESTED_FIELD);
}

#[cfg(test)]
mod tests {
    use super::{NESTED_FIELD, check};
    use crate::Report;

    #[test]
    fn a_nested_field_beside_a_guard_is_found() {
        let count = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", text, &mut report);
            report.findings.len()
        };
        assert_eq!(count(NESTED_FIELD), 1);
        assert_eq!(count(&NESTED_FIELD.replace(" if device.children > 0", "")), 0);
        assert_eq!(count(&NESTED_FIELD.replace("Surface { chain: Chain::Back { .. }, .. }", "surface")), 0);
        assert_eq!(count(&NESTED_FIELD.replace("chain: Chain::Back { .. }", "chain")), 0);
    }
}

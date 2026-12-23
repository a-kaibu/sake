//! 列挙子の中の列挙子を、条件付きの腕で比べる形。place_ty.rs の「index out of bounds」で止まる。

use syn::visit::Visit;
use syn::{Arm, ExprMatch, Pat};

use super::guards::path_text;
use crate::Report;

const NESTED: &str = "列挙子の中の列挙子を比べる条件付きの腕 (`E::V(F::W) if ..`) と、同じ外の列挙子の他の腕を並べると Flux が止まる (place_ty.rs の index out of bounds。腕の中で if を使う)";

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    if !text.lines().any(|line| line.contains(") if ") && line.contains(" => ")) {
        return;
    }
    if let Ok(file) = report.parsed(text) {
        Nested { path, report }.visit_file(&file);
    }
}

struct Nested<'a> {
    path: &'a str,
    report: &'a mut Report,
}

impl<'ast> Visit<'ast> for Nested<'_> {
    fn visit_expr_match(&mut self, node: &'ast ExprMatch) {
        if nested_guard(node) {
            self.report.add(self.path, node.match_token.span.start().line, NESTED);
        }
        syn::visit::visit_expr_match(self, node);
    }
}

/// 値を一つだけ持つ列挙子 (`E::V(..)`) の道と、その中の型紙。二つ以上の値を持つ列挙子では止まらない (oleaut32/variant/change/amount.rs)。
fn single(arm: &Arm) -> Option<(String, &Pat)> {
    let Pat::TupleStruct(pat) = &arm.pat else { return None };
    (pat.path.segments.len() == 2 && pat.elems.len() == 1).then_some((path_text(&pat.path), pat.elems.first()?))
}

// match value { Value::Plain(Kind::Unsigned) if eax == u32::MAX => .., Value::Plain(kind) => .., .. }
// (x64 への答え、sake-win64/call.rs。PR #383 の flux の失敗)
fn nested_guard(node: &ExprMatch) -> bool {
    let guarded = |arm: &Arm| {
        let (outer, inner) = single(arm).filter(|_| arm.guard.is_some())?;
        matches!(inner, Pat::Path(inner) if inner.path.segments.len() == 2).then_some(outer)
    };
    node.arms.iter().filter_map(guarded).any(|outer| node.arms.iter().filter(|arm| single(arm).is_some_and(|(other, _)| other == outer)).count() > 1)
}

const SAMPLE: &str = "
fn sample(value: Value, eax: u32) -> u64 {
    match value {
        Value::Plain(Kind::Unsigned) if eax == u32::MAX => u64::MAX,
        Value::Plain(kind) => widened(kind, eax),
        Value::Single => 0,
    }
}
";

pub(super) fn nested_variant(repo: &mut crate::Repo) {
    repo.append("crates/sake-win64/src/call.rs", SAMPLE);
}

#[cfg(test)]
mod tests {
    use super::{SAMPLE, check};
    use crate::Report;

    #[test]
    fn a_guard_on_a_variant_inside_a_variant_is_found() {
        let found = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", text, &mut report);
            report.findings.len()
        };
        assert_eq!(found(SAMPLE), 1);
        assert_eq!(found(&SAMPLE.replace(" if eax == u32::MAX", "")), 0);
        assert_eq!(found(&SAMPLE.replace("Value::Plain(kind)", "Value::Other(kind)")), 0);
        assert_eq!(found(&SAMPLE.replace("Kind::Unsigned)", "Kind::Unsigned, _)")), 0);
    }
}

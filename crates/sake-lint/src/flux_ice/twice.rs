//! `Some` の中の複数の列挙子を、同じ条件の腕と条件なしの腕で二度分ける形。place_ty.rs の「index out of bounds」で止まる。

use syn::visit::Visit;
use syn::{ExprMatch, Ident, Pat};

use super::guards::{name, path_text};
use crate::Report;

const TWICE: &str = "Some の中の複数の列挙子を同じ条件の腕と条件なしの腕で二度分けると Flux が止まる (place_ty.rs の index out of bounds。let Some で None を先に片付け、各腕の中で if を使う)";

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    if !text.contains("Some(") {
        return;
    }
    if let Ok(file) = report.parsed(text) {
        Twice { path, report }.visit_file(&file);
    }
}

struct Twice<'a> {
    path: &'a str,
    report: &'a mut Report,
}

impl<'ast> Visit<'ast> for Twice<'_> {
    fn visit_expr_match(&mut self, node: &'ast ExprMatch) {
        if repeated_guard_in_some(node) {
            self.report.add(self.path, node.match_token.span.start().line, TWICE);
        }
        syn::visit::visit_expr_match(self, node);
    }
}

/// match object { Some(Object::Brush(_)) if in_use => .., Some(Object::Palette(_)) if in_use => .., Some(Object::Brush(_) | Object::Palette(_)) => .. }
/// (DeleteObject の答え、gdi32/deletion.rs)
fn repeated_guard_in_some(node: &ExprMatch) -> bool {
    let mut seen: Vec<(&Ident, String)> = Vec::new();
    let mut arms = node.arms.iter();
    while let Some(arm) = arms.next() {
        let Some((_, cond)) = &arm.guard else { continue };
        let Some(flag) = name(cond) else { continue };
        let mut guarded = Vec::new();
        parted_in_some(&arm.pat, false, &mut guarded);
        for tag in guarded {
            let mut again = Vec::new();
            arms.as_slice().iter().filter(|other| other.guard.is_none()).for_each(|other| parted_in_some(&other.pat, false, &mut again));
            if !again.contains(&tag) {
                continue;
            }
            if seen.iter().any(|(kept, other)| *kept == flag && *other != tag) {
                return true;
            }
            seen.push((flag, tag));
        }
    }
    false
}

/// 型紙の `Some` の中 (`inside`) の、値を持つ列挙子 (`E::V(..)`) の道 (`|` の中も)。
fn parted_in_some(pat: &Pat, inside: bool, found: &mut Vec<String>) {
    match pat {
        Pat::TupleStruct(part) if part.path.is_ident("Some") => part.elems.iter().for_each(|elem| parted_in_some(elem, true, found)),
        Pat::TupleStruct(part) if inside && part.path.segments.len() == 2 => found.push(path_text(&part.path)),
        Pat::Or(or) => or.cases.iter().for_each(|case| parted_in_some(case, inside, found)),
        Pat::Paren(paren) => parted_in_some(&paren.pat, inside, found),
        // 値を持つ列挙子でない型紙 (syn の Pat は列挙子が増えうるので、残りも何もしない)。
        Pat::Const(_) | Pat::Ident(_) | Pat::Lit(_) | Pat::Macro(_) | Pat::Path(_) | Pat::Range(_) | Pat::Reference(_) | Pat::Rest(_) | Pat::Slice(_) | Pat::Struct(_) | Pat::Tuple(_) | Pat::TupleStruct(_) | Pat::Type(_) | Pat::Verbatim(_) | Pat::Wild(_) | _ => {}
    }
}

const GUARDED_TWICE_IN_SOME: &str = "
fn sample(object: Option<&Object>, in_use: bool) -> u32 {
    match object {
        None => 0,
        Some(Object::Brush(_)) if in_use => 1,
        Some(Object::Palette(_)) if in_use => 2,
        Some(Object::Brush(_) | Object::Palette(_)) => 3,
    }
}
";

pub(super) fn guarded(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/gdi32/deletion.rs", GUARDED_TWICE_IN_SOME);
}

#[cfg(test)]
mod tests {
    use super::{GUARDED_TWICE_IN_SOME, check};
    use crate::Report;

    #[test]
    fn variants_parted_twice_inside_some_are_found() {
        let found = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", text, &mut report);
            report.findings.len()
        };
        let twice = GUARDED_TWICE_IN_SOME;
        assert_eq!(found(twice), 1);
        assert_eq!(found(&twice.replace("Some(Object::Palette(_)) if in_use => 2,", "")), 0);
        assert_eq!(found(&twice.replace("Some(Object::Brush(_) | Object::Palette(_)) => 3,", "Some(Object::Pen(_)) => 3,")), 0);
    }
}

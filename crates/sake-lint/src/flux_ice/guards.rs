//! Flux が match の合流で止まった二つの形。判定は一つの match の中で完結する。

use syn::visit::Visit;
use syn::{Arm, Expr, ExprMatch, Ident, Pat};

use crate::Report;

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    // 条件付きの組の腕がない大半のファイルでは構文木をたどらない。
    if !text.split(')').skip(1).any(|tail| tail.trim_start().starts_with("if")) {
        return;
    }
    if let Ok(file) = report.parsed(text) {
        Guards { path, report }.visit_file(&file);
    }
}

struct Guards<'a> {
    path: &'a str,
    report: &'a mut Report,
}

impl<'ast> Visit<'ast> for Guards<'_> {
    fn visit_expr_match(&mut self, node: &'ast ExprMatch) {
        let line = node.match_token.span.start().line;
        if sibling_guard(node) {
            self.report.add(self.path, line, "同じ値の欄を Some の条件とメソッドの受け手に使うと Flux が合流で止まる (条件を先に判定し let Some で取り出す)");
        }
        if repeated_guard(node) {
            self.report.add(self.path, line, "複数の列挙子を同じ条件の有無で二度ずつ分けると Flux が合流で止まる (各腕の中で if を使う)");
        }
        syn::visit::visit_expr_match(self, node);
    }
}

fn name(expr: &Expr) -> Option<&Ident> {
    let Expr::Path(path) = expr else { return None };
    path.path.get_ident()
}

// match b.playing { Some(p) if b.active => b.advance(p)..., ... }
fn sibling_guard(node: &ExprMatch) -> bool {
    let Expr::Field(source) = &*node.expr else { return false };
    let Some(owner) = name(&source.base) else { return false };
    node.arms.iter().any(|arm| {
        let Some((_, condition)) = &arm.guard else { return false };
        let Expr::Field(field) = &**condition else { return false };
        let Pat::TupleStruct(pat) = &arm.pat else { return false };
        if name(&field.base) != Some(owner) || !pat.path.is_ident("Some") || !matches!(pat.elems.first(), Some(Pat::Ident(_))) {
            return false;
        }
        let mut receiver = &*arm.body;
        while let Expr::MethodCall(call) = receiver {
            if name(&call.receiver) == Some(owner) {
                return true;
            }
            receiver = &call.receiver;
        }
        false
    })
}

fn variant(arm: &Arm) -> Option<(&Ident, &Ident)> {
    let Pat::TupleStruct(pat) = &arm.pat else { return None };
    let mut path = pat.path.segments.iter();
    let pair = (&path.next()?.ident, &path.next()?.ident);
    path.next().is_none().then_some(pair)
}

// 判定対象は同じ enum で、条件なしの腕もある異なる二種類以上の列挙子。
fn repeated_guard(node: &ExprMatch) -> bool {
    let mut seen = Vec::new();
    let mut arms = node.arms.iter();
    while let Some(arm) = arms.next() {
        let Some((_, cond)) = &arm.guard else { continue };
        let (Some(flag), Some((kind, tag))) = (name(cond), variant(arm)) else { continue };
        if !arms.as_slice().iter().any(|other| other.guard.is_none() && variant(other) == Some((kind, tag))) {
            continue;
        }
        if seen.iter().any(|&(f, k, t)| f == flag && k == kind && t != tag) {
            return true;
        }
        seen.push((flag, kind, tag));
    }
    false
}

const FIELD: &str = "
mod flux_field {
    struct Buffer {
        playing: Option<u64>,
        active: bool,
    }

    impl Buffer {
        fn advance(&self, play: u64) -> u64 {
            play
        }
    }

    fn sample(b: &Buffer) -> u64 {
        match b.playing {
            Some(play)
                if b.active => b.advance(play).saturating_sub(1),
            _ => 0,
        }
    }
}
";

const VARIANTS: &str = "
mod flux_variants {
    enum Brush {
        Solid(u32),
        Dib(u32),
    }

    fn checker(_: u32) {}
    fn solid(_: u32) {}
    fn reject() {}
    fn pattern(_: u32) {}

    fn sample(brush: Brush, mono: bool) {
        match brush {
            Brush::Solid(c) if mono => checker(c),
            Brush::Solid(c) => solid(c),
            Brush::Dib(..) if mono => reject(),
            Brush::Dib(colors) => pattern(colors),
        }
    }
}
";

pub(super) fn field(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/dsound/notify.rs", FIELD);
}

pub(super) fn variants(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/gdi/draw.rs", VARIANTS);
}

#[cfg(test)]
mod tests {
    use super::{FIELD, VARIANTS, check};
    use crate::Report;

    #[test]
    fn guards_are_local_to_one_match_and_receiver() {
        let count = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", text, &mut report);
            report.findings.len()
        };
        assert_eq!(count(FIELD), 1);
        assert_eq!(count(VARIANTS), 1);
        assert_eq!(count(&FIELD.replace("b.active", "other.active")), 0);
        assert_eq!(count(&FIELD.replace("b.advance", "other.advance")), 0);
        assert_eq!(count(&VARIANTS.replace("Dib(..) if mono", "Dib(..) if flag")), 0);
        assert_eq!(count(&VARIANTS.replace("Brush::Dib", "Other::Dib")), 0);
        assert_eq!(count("fn ok() { match b { B::A(..) if mono => (), B::A(x) => a(x) } match b { B::B(..) if mono => (), B::B(x) => b(x) } }"), 0);
        assert_eq!(count("fn ok() { match b { B::A(x) => if mono { a(x) }, B::B(y) => if mono { b(y) } } }"), 0);
        assert_eq!(count("fn ok() { /* match b.x { Some(x) if b.y => b.f(x), _ => 0 } */ }"), 0);
    }
}

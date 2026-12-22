//! Flux が、match の答えの合流で止まる形 (D3DDisassemble の PR #242 の flux の失敗)。
//!
//! - 腕ごとに別の、組の欄を可変で借りて、その要素を読む (`let kept = match kind { 1 => &mut extras.offsets, 2 => &mut extras.dimensions, _ => continue };` と `kept.0`):
//!   place_ty.rs の内部エラーで止まった (頭の語の修飾、d3dcompiler/disassemble/instruction.rs)。腕ごとに欄へ入れる。
//! - 何にも合う条件付きの腕 (`_ if hex => ..`) と、条件付きの列挙子の腕と、同じ列挙子を `|` でまとめた腕を並べる:
//!   type_env.rs の「unexpected types」で止まった (即値の書き方、d3dcompiler/disassemble/numbers.rs)。列挙子を一度だけ分けて、腕の中で if を使う。

use syn::visit::Visit;
use syn::{Arm, Block, Expr, ExprField, ExprMatch, Ident, Local, Member, Pat, Stmt};

use crate::{Repo, Report};

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    if !text.contains("=> &mut ") && !text.contains(" _ if ") {
        return;
    }
    if let Ok(file) = report.parsed(text) {
        Picks { path, report }.visit_file(&file);
    }
}

struct Picks<'a> {
    path: &'a str,
    report: &'a mut Report,
}

impl<'ast> Visit<'ast> for Picks<'_> {
    fn visit_block(&mut self, node: &'ast Block) {
        for (at, stmt) in node.stmts.iter().enumerate() {
            if let Stmt::Local(Local { pat: Pat::Ident(kept), init: Some(init), .. }) = stmt
                && let Expr::Match(picked) = &*init.expr
                && picked.arms.iter().filter(|arm| lends_field(&arm.body)).count() > 1
            {
                let mut read = Read { name: &kept.ident, found: false };
                node.stmts.iter().skip(at).for_each(|stmt| read.visit_stmt(stmt));
                if read.found {
                    self.report.add(self.path, picked.match_token.span.start().line, "match の腕ごとに別の組の欄を可変で借り、その要素を読むと Flux が ICE で止まる (place_ty.rs。腕ごとに欄へ入れる)");
                }
            }
        }
        syn::visit::visit_block(self, node);
    }

    fn visit_expr_match(&mut self, node: &'ast ExprMatch) {
        let line = node.match_token.span.start().line;
        if repeated_after_wild(node) {
            self.report.add(self.path, line, "何にも合う条件付きの腕と、条件の有無で同じ列挙子を二度分ける腕を並べると Flux が ICE で止まる (type_env.rs の unexpected types。列挙子を一度だけ分けて腕の中で if を使う)");
        }
        syn::visit::visit_expr_match(self, node);
    }
}

/// 変数 `name` の、組の要素 (`name.0`) を読むか。
struct Read<'a> {
    name: &'a Ident,
    found: bool,
}

impl<'ast> Visit<'ast> for Read<'_> {
    fn visit_expr_field(&mut self, node: &'ast ExprField) {
        self.found |= matches!(node.member, Member::Unnamed(_)) && matches!(&*node.base, Expr::Path(base) if base.path.is_ident(self.name));
        syn::visit::visit_expr_field(self, node);
    }
}

/// `&mut 値.欄` の形か。
fn lends_field(body: &Expr) -> bool {
    matches!(body, Expr::Reference(lent) if lent.mutability.is_some() && matches!(&*lent.expr, Expr::Field(_)))
}

/// 型紙の中の、中身の無い列挙子の名前。
fn units(pat: &Pat) -> Vec<String> {
    if let Pat::Or(cases) = pat {
        return cases.cases.iter().flat_map(units).collect();
    }
    let Pat::Path(unit) = pat else { return Vec::new() };
    vec![unit.path.segments.iter().map(|part| part.ident.to_string()).collect::<Vec<_>>().join("::")]
}

fn repeated_after_wild(node: &ExprMatch) -> bool {
    let guarded = |arm: &&Arm| arm.guard.is_some();
    let whole: Vec<String> = node.arms.iter().filter(|arm| arm.guard.is_none() && matches!(arm.pat, Pat::Or(_))).flat_map(|arm| units(&arm.pat)).collect();
    node.arms.iter().filter(guarded).any(|arm| matches!(arm.pat, Pat::Wild(_)))
        && node.arms.iter().filter(guarded).flat_map(|arm| units(&arm.pat)).any(|unit| whole.contains(&unit))
}

const LENT: &str = "
fn broken_lent(extras: &mut Extras, kind: u32, value: u32) {
    let kept = match kind {
        1 => &mut extras.offsets,
        2 => &mut extras.dimensions,
        _ => return,
    };
    *kept = (kept.0.saturating_add(1), value);
}
";

const REPEATED: &str = "
fn broken_repeated(numbers: Numbers, hex: bool, edge: bool, value: u32) -> Option<String> {
    match numbers {
        _ if hex => None,
        Numbers::Int => small(value),
        Numbers::Guess if edge => small(value),
        Numbers::Float | Numbers::Guess => Some(single(value)),
    }
}
";

/// 自己試験: 修飾の種類で分けて、入れる欄を借りる。
pub(super) fn lent(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3dcompiler/disassemble/instruction.rs", LENT);
}

/// 自己試験: 16 進かどうかと、値の形の条件を一つの match に並べる。
pub(super) fn repeated(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3dcompiler/disassemble/numbers.rs", REPEATED);
}

#[cfg(test)]
mod tests {
    use super::{LENT, REPEATED, check};
    use crate::Report;

    fn count(text: &str) -> usize {
        let mut report = Report::new("flux-ice");
        check("sample.rs", text, &mut report);
        report.findings.len()
    }

    #[test]
    fn a_picked_pair_is_found() {
        assert_eq!(count(LENT), 1);
        assert_eq!(count(&LENT.replace("2 => &mut extras.dimensions,", "")), 0);
        assert_eq!(count(&LENT.replace("kept.0.saturating_add(1)", "1")), 0);
    }

    #[test]
    fn a_repeated_unit_is_found() {
        assert_eq!(count(REPEATED), 1);
        assert_eq!(count(&REPEATED.replace("_ if hex => None,", "")), 0);
        assert_eq!(count(&REPEATED.replace(" if edge", "")), 0);
        assert_eq!(count(&REPEATED.replace("Numbers::Float | Numbers::Guess", "Numbers::Float")), 0);
    }
}

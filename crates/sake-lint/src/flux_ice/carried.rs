//! Flux が合流で止まる形: for の中で `&mut` で貸した変数を、同じ並びの後の、else の無い `if let` の中で欄へ移す。

use syn::visit::Visit;
use syn::{Block, Expr, ExprAssign, ExprReference, Ident, Stmt};

use crate::Report;

const WHY: &str = "for の中で &mut で貸した変数を、後の if let の中で欄へ移すと Flux が合流で止まる (E0999 error jumping to join point。先に Option を take で取り出し、貸した後で条件なしに戻す)";

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    if !text.contains("if let ") || !text.contains("for ") {
        return;
    }
    if let Ok(file) = report.parsed(text) {
        Carried { path, report }.visit_file(&file);
    }
}

struct Carried<'a> {
    path: &'a str,
    report: &'a mut Report,
}

fn name(expr: &Expr) -> Option<&Ident> {
    let Expr::Path(path) = expr else { return None };
    path.path.get_ident()
}

/// `&mut 変数` で貸した変数。
#[derive(Default)]
struct Lent(Vec<Ident>);

impl<'ast> Visit<'ast> for Lent {
    fn visit_expr_reference(&mut self, node: &'ast ExprReference) {
        if node.mutability.is_some() {
            self.0.extend(name(&node.expr).cloned());
        }
        syn::visit::visit_expr_reference(self, node);
    }
}

/// 貸した変数を欄へ移す代入が中にあるか。
struct Moves<'a> {
    lent: &'a [Ident],
    found: bool,
}

impl<'ast> Visit<'ast> for Moves<'_> {
    fn visit_expr_assign(&mut self, node: &'ast ExprAssign) {
        self.found |= matches!(&*node.left, Expr::Field(_)) && name(&node.right).is_some_and(|moved| self.lent.contains(moved));
        syn::visit::visit_expr_assign(self, node);
    }
}

impl<'ast> Visit<'ast> for Carried<'_> {
    fn visit_block(&mut self, node: &'ast Block) {
        let mut lent = Lent::default();
        for stmt in &node.stmts {
            match stmt {
                Stmt::Expr(Expr::ForLoop(each), _) => lent.visit_block(&each.body),
                Stmt::Expr(Expr::If(branch), _) if branch.else_branch.is_none() && matches!(&*branch.cond, Expr::Let(_)) => {
                    let mut moves = Moves { lent: &lent.0, found: false };
                    moves.visit_block(&branch.then_branch);
                    if moves.found {
                        self.report.add(self.path, branch.if_token.span.start().line, WHY);
                    }
                }
                Stmt::Expr(..) | Stmt::Local(_) | Stmt::Item(_) | Stmt::Macro(_) => {}
            }
        }
        syn::visit::visit_block(self, node);
    }
}

const ROTATED: &str = "
fn rotate(d3d: &mut D3d9, api: &'static str, this: u32, chain: Vec<u32>, mut carried: Pixels) -> Result<(), End> {
    for back in chain.into_iter().rev() {
        std::mem::swap(&mut d3d.image_mut(api, back)?.pixels, &mut carried);
    }
    if let Some(flip) = &mut d3d.device_mut(api, this)?.backs.flip {
        flip.front = carried;
    }
    Ok(())
}
";

pub(super) fn rotated(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/d3d9/present.rs", ROTATED);
}

#[cfg(test)]
mod tests {
    use super::{ROTATED, check};
    use crate::Report;

    #[test]
    fn only_a_lent_local_moved_under_a_condition_is_found() {
        let count = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", text, &mut report);
            report.findings.len()
        };
        assert_eq!(count(ROTATED), 1);
        for (from, to) in [
            ("&mut carried);", "&mut other);"),
            ("flip.front = carried;", "flip.front = Pixels::Depth;"),
            ("    if let Some(flip) = &mut d3d.device_mut(api, this)?.backs.flip {\n        flip.front = carried;\n    }\n", "    d3d.device_mut(api, this)?.backs.flip = Some(flip);\n"),
        ] {
            assert_eq!(count(&ROTATED.replace(from, to)), 0, "{from} -> {to}");
        }
    }
}

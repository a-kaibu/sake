//! Flux が if の合流で止まる形。MCI の WAVE の装置 (winmm/mciwave.rs、winmm/mciwords.rs) を足したときに見つけた。
//!
//! - 呼び出しへ渡した変数から借りた値の欄を `if let` で分け、中で同じ変数を使ってから合流する
//!   (`if let Some(ended) = deck(ctx, id)?.ended { ctx.env().signal(ended)?; }`): 「error jumping to join point」で止まった。
//!   欄を先に `let` で写す。中が `return` で終われば合流しないので止まらない (ddraw/surface.rs)。
//! - if と else の値を組で作り、組の中の列挙子の引数で `?` を使う (`if .. { (item, Track::Number(number(word)?)) } else { .. }`):
//!   type_env.rs の「unexpected type with free vars」で止まった。`?` の値を先に `let` で受ける。
//!   `Some(raw.first_chunk::<8>()?)` は Flux が通す (fixed3d/block.rs)。

use syn::visit::Visit;
use syn::{Block, Expr, ExprIf, Ident, Stmt};

use super::guards::name;
use crate::Report;

const BORROWED: &str = "呼び出しへ渡した変数から借りた値の欄を if let で分け、中で同じ変数を使って合流すると Flux が止まる (error jumping to join point。欄を先に let で写す)";
const BUILT: &str = "if と else の値の組の中で、列挙子の引数に ? を使うと Flux が ICE で止まる (unexpected type with free vars。? の値を先に let で受ける)";

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    if !text.contains(")?") {
        return;
    }
    if let Ok(file) = report.parsed(text) {
        Joins { path, report }.visit_file(&file);
    }
}

struct Joins<'a> {
    path: &'a str,
    report: &'a mut Report,
}

impl<'ast> Visit<'ast> for Joins<'_> {
    fn visit_expr_if(&mut self, node: &'ast ExprIf) {
        let line = node.if_token.span.start().line;
        if borrowed_field(node) {
            self.report.add(self.path, line, BORROWED);
        }
        if node.else_branch.is_some() && (built_tuple(&node.then_branch) || node.else_branch.as_ref().is_some_and(|(_, other)| matches!(&**other, Expr::Block(block) if built_tuple(&block.block)))) {
            self.report.add(self.path, line, BUILT);
        }
        syn::visit::visit_expr_if(self, node);
    }
}

/// `if let .. = f(変数, ..)?.欄 { .. 変数 .. }` で、中が `return` で終わらないか。
fn borrowed_field(node: &ExprIf) -> bool {
    let Expr::Let(bound) = &*node.cond else { return false };
    let Expr::Field(field) = &*bound.expr else { return false };
    let Expr::Try(tried) = &*field.base else { return false };
    let Expr::Call(call) = &*tried.expr else { return false };
    let leaves = matches!(node.then_branch.stmts.last(), Some(Stmt::Expr(Expr::Return(_), _)));
    !leaves && call.args.iter().filter_map(name).any(|given| {
        let mut uses = Uses { given, found: false };
        uses.visit_block(&node.then_branch);
        uses.found
    })
}

/// 変数 `given` を使うか。
struct Uses<'a> {
    given: &'a Ident,
    found: bool,
}

impl<'ast> Visit<'ast> for Uses<'_> {
    fn visit_ident(&mut self, node: &'ast Ident) {
        self.found |= node == self.given;
    }
}

/// 枝の値が、`?` を引数に持つ列挙子 (大文字で始まる関数。Flux が通す `Some` は除く) の入った組か。
fn built_tuple(block: &Block) -> bool {
    let Some(Stmt::Expr(Expr::Tuple(tuple), None)) = block.stmts.last() else { return false };
    tuple.elems.iter().any(|part| {
        let Expr::Call(call) = part else { return false };
        let Expr::Path(path) = &*call.func else { return false };
        let variant = path.path.segments.last().is_some_and(|last| last.ident != "Some" && last.ident.to_string().starts_with(|c: char| c.is_ascii_uppercase()));
        variant && call.args.iter().any(|arg| matches!(arg, Expr::Try(_)))
    })
}

const BORROWED_FIELD: &str = "
fn broken_join(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<(), End> {
    if let Some(ended) = deck(ctx, id)?.ended {
        ctx.signal(ended)?;
    }
    Ok(())
}
";

const BUILT_TUPLE: &str = "
fn broken_tuple(flags: &[&str], all: bool) -> Result<(usize, Track), Wrong> {
    let read = if all {
        (0, Track::Whole)
    } else {
        (1, Track::Number(number(flags)?))
    };
    Ok(read)
}
";

/// 自己試験: 終わりを待つイベントを、借りた装置の欄から if let で取り出して知らせる。
pub(super) fn borrowed(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/winmm/mciwave.rs", BORROWED_FIELD);
}

/// 自己試験: status の曲の番号を、if の枝の値の組の中で読む。
pub(super) fn built(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/winmm/mciwords.rs", BUILT_TUPLE);
}

#[cfg(test)]
mod tests {
    use super::{BORROWED_FIELD, BUILT_TUPLE, check};
    use crate::Report;

    fn count(text: &str) -> usize {
        let mut report = Report::new("flux-ice");
        check("crates/sake/src/win/winmm/mciwave.rs", text, &mut report);
        report.findings.len()
    }

    #[test]
    fn joins_that_stop_flux_are_found() {
        assert_eq!(count(BORROWED_FIELD), 1);
        assert_eq!(count(&BORROWED_FIELD.replace("ctx.signal(ended)?;", "return ctx.signal(ended);")), 0);
        assert_eq!(count(&BORROWED_FIELD.replace("ctx.signal(ended)?;", "signal(ended)?;")), 0);
        assert_eq!(count(BUILT_TUPLE), 1);
        assert_eq!(count(&BUILT_TUPLE.replace("number(flags)?", "at")), 0);
        assert_eq!(count(&BUILT_TUPLE.replace("Track::Whole", "None").replace("Track::Number", "Some")), 0);
    }
}

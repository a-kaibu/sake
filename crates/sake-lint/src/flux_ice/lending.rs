//! Flux が自分の欄への書き込みで止まる形: 自分を可変で借りる方法の引数で自分の欄を読み、同じ並びの後で自分の欄へ直に書く。
//!
//! 借りる呼び出しを `?` で抜けて値を束ねるときは、欄の方法の呼び出し (`self.tiles.insert(..)`) でも止まる (模様のブラシの登録、gdi32/tile.rs)。
//! 方法がこのファイルに無ければ、可変で借りるかを読めないので、借りるものとして数える (登録の方法は gdi32/mod.rs にある)。

use std::collections::BTreeSet;

use syn::visit::Visit;
use syn::{Block, Expr, ExprField, ExprMethodCall, FnArg, ImplItemFn, Member, Stmt};

use crate::Report;

const WHY: &str = "self を可変で借りる方法の引数で self の欄を読み、その後で self の欄へ直に書くと Flux が ICE で止まる (place_ty.rs の cannot unfold・invalid field projection。欄を先に変数へ読む)";

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    if !text.contains("&mut self") {
        return;
    }
    let Ok(file) = report.parsed(text) else { return };
    let mut methods = Lending::default();
    methods.visit_file(&file);
    let mut found = Written { methods, lines: Vec::new() };
    found.visit_file(&file);
    for line in found.lines {
        report.add(path, line, WHY);
    }
}

/// このファイルの方法の名前。
#[derive(Default)]
struct Lending {
    /// 自分を可変で借りる方法。
    mutable: BTreeSet<String>,
    /// 自分を可変では借りない方法。
    shared: BTreeSet<String>,
}

impl<'ast> Visit<'ast> for Lending {
    fn visit_impl_item_fn(&mut self, node: &'ast ImplItemFn) {
        if let Some(FnArg::Receiver(receiver)) = node.sig.inputs.first()
            && receiver.reference.is_some()
            && receiver.mutability.is_some()
        {
            self.mutable.insert(node.sig.ident.to_string());
        } else {
            self.shared.insert(node.sig.ident.to_string());
        }
        syn::visit::visit_impl_item_fn(self, node);
    }
}

fn is_self(expr: &Expr) -> bool {
    matches!(expr, Expr::Path(path) if path.path.is_ident("self"))
}

/// 自分の欄 (`self.欄` とその中) を読むか。
#[derive(Default)]
struct Reads(bool);

impl<'ast> Visit<'ast> for Reads {
    fn visit_expr_field(&mut self, node: &'ast ExprField) {
        self.0 |= is_self(&node.base) && matches!(node.member, Member::Named(_));
        syn::visit::visit_expr_field(self, node);
    }
}

/// 同じ並びの、可変で借りる呼び出しの行と、その後の欄への書き込み。
struct Written {
    methods: Lending,
    lines: Vec<usize>,
}

impl Written {
    /// `call` が、自分の欄を引数で読む、自分を可変で借りる呼び出しか。`unread` なら、このファイルに無い方法も借りるものとする。
    fn lends(&self, call: &ExprMethodCall, unread: bool) -> bool {
        let name = call.method.to_string();
        let mutable = self.methods.mutable.contains(&name) || unread && !self.methods.shared.contains(&name);
        let mut reads = Reads::default();
        for arg in &call.args {
            reads.visit_expr(arg);
        }
        is_self(&call.receiver) && mutable && reads.0
    }
}

/// 文そのものか `let` の右辺の式。
const fn whole(stmt: &Stmt) -> Option<&Expr> {
    match stmt {
        Stmt::Expr(expr, _) => Some(expr),
        Stmt::Local(local) => match &local.init {
            Some(init) => Some(&init.expr),
            None => None,
        },
        Stmt::Item(_) | Stmt::Macro(_) => None,
    }
}

impl<'ast> Visit<'ast> for Written {
    fn visit_block(&mut self, node: &'ast Block) {
        let mut lent = None;
        // `?` で抜けて値を束ねた、借りる呼び出しの行。
        let mut tried = None;
        for stmt in &node.stmts {
            match whole(stmt) {
                Some(Expr::MethodCall(call)) if self.lends(call, false) => lent = Some(call.dot_token.span.start().line),
                Some(Expr::Try(attempt)) => {
                    if let Expr::MethodCall(call) = &*attempt.expr
                        && self.lends(call, matches!(stmt, Stmt::Local(_)))
                    {
                        lent = self.lends(call, false).then(|| call.dot_token.span.start().line);
                        // 値を束ねない `f(..)?;` は止まらない (sake-cpu の stack.rs の enter)。
                        tried = matches!(stmt, Stmt::Local(_)).then(|| call.dot_token.span.start().line);
                    }
                }
                Some(Expr::MethodCall(call)) => {
                    if let (Expr::Field(field), Some(line)) = (&*call.receiver, tried)
                        && is_self(&field.base)
                    {
                        self.lines.push(line);
                        (lent, tried) = (None, None);
                    }
                }
                Some(Expr::Assign(assign)) => {
                    if let (Expr::Field(field), Some(line)) = (&*assign.left, lent)
                        && is_self(&field.base)
                    {
                        self.lines.push(line);
                        (lent, tried) = (None, None);
                    }
                }
                _ => {}
            }
        }
        syn::visit::visit_block(self, node);
    }
}

const LENT: &str = "
impl Pointer {
    fn broken(&mut self, to: Point) {
        self.lent(Travel { x: to.x.wrapping_sub(self.at.x), y: 0, wheel: 0 });
        self.at = to;
    }

    fn lent(&mut self, more: Travel) {
        self.travel = more;
    }
}
";

const KEPT_ELSEWHERE: &str = "
impl Gdi {
    fn broken(&mut self, tile: Tile) -> Option<Hgdi> {
        let handle = self.registered(Object::Brush(Brush::Tile(self.handles.coming(Family::Brush)?)))?;
        self.tiles.insert(handle, tile);
        Some(handle)
    }
}
";

const KEPT: &str = "
impl Gdi {
    fn broken(&mut self, tile: Tile) -> Option<Hgdi> {
        let handle = self.taken(Hgdi(self.next))?;
        self.tiles.insert(handle, tile);
        Some(handle)
    }

    fn taken(&mut self, handle: Hgdi) -> Option<Hgdi> {
        self.next = self.next.checked_add(1)?;
        Some(handle)
    }
}
";

/// 自己試験: 次の番号を引数で読んで登録し、抜けなければ欄の表へ入れる。
pub(super) fn kept(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/gdi32/tile.rs", KEPT);
}

/// 自己試験: 他のファイルにある登録の方法の引数で、次のハンドルを読む。
pub(super) fn kept_elsewhere(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/gdi32/tile.rs", KEPT_ELSEWHERE);
}

pub(super) fn lent(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/user32/input/pointer.rs", LENT);
}

#[cfg(test)]
mod tests {
    use super::{KEPT, KEPT_ELSEWHERE, LENT, check};
    use crate::Report;

    /// 止まるのは、可変で借りる方法の引数で欄を読み、その後で欄へ直に書くときだけ (Flux で一つずつ確かめた形)。
    #[test]
    fn only_a_read_in_a_lending_call_before_a_write_is_found() {
        let count = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", text, &mut report);
            report.findings.len()
        };
        assert_eq!(count(LENT), 1);
        for (from, to, found) in [
            ("self.lent(Travel", "let _got = self.lent(Travel", 1),
            ("fn lent(&mut self", "fn lent(&self", 0),
            ("self.at.x", "self.left()", 0),
            ("self.at = to;", "self.at.x = to.x;", 0),
            ("self.at = to;", "", 0),
        ] {
            assert_eq!(count(&LENT.replace(from, to)), found, "{from} -> {to}");
        }
        assert_eq!(count(KEPT_ELSEWHERE), 1);
        for (from, to) in [
            ("self.handles.coming(Family::Brush)?", "coming"),
            ("Some(handle)\n    }\n", "Some(handle)\n    }\n\n    fn registered(&self, object: Object) -> Option<Hgdi> {\n        None\n    }\n"),
        ] {
            assert_eq!(count(&KEPT_ELSEWHERE.replace(from, to)), 0, "{from} -> {to}");
        }
        assert_eq!(count(KEPT), 1);
        for (from, to) in [
            ("self.taken(Hgdi(self.next))?", "self.taken(next)?"),
            ("self.taken(Hgdi(self.next))?", "self.taken(Hgdi(self.next)).unwrap_or(next)"),
            ("fn taken(&mut self", "fn taken(&self"),
            ("self.tiles.insert(handle, tile);", ""),
            ("let handle = self.taken", "self.taken"),
        ] {
            assert_eq!(count(&KEPT.replace(from, to)), 0, "{from} -> {to}");
        }
    }
}

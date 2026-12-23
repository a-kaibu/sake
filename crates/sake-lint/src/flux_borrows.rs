//! 規則 flux-borrows: 篩型の検査器 (Flux) が止まる、借りと閉包の形。値の欄を読みながら同じ値を可変で借りる呼び出しを条件の中だけで行う、
//! insert で入れた値の欄を可変で借りる、束ねた filter の繰り返しを閉包の all で読む、successors の後に閉包の map を続ける、
//! 閉包の filter をそのまま返す、借りた値の二つの欄を take_while の閉包で読む。

use std::collections::BTreeSet;

use quote::ToTokens;
use syn::visit::Visit;
use syn::{Block, Expr, ExprClosure, ExprField, ExprIf, ExprMethodCall, ExprReference, ImplItemFn, ItemFn, Local, Pat, ReturnType, Signature, Stmt, Type};

use crate::flux_views::closes;
use crate::{Report, Repo, Rule};

const READ: &str = "if の中の文で、self でない値の欄を引数に読みながら同じ値を可変で借りるメソッドを呼ぶ (x.extend(p, x.aim)) と Flux が ICE で止まる (place_ty.rs の ICE か type_env.rs の unexpected types。欄を中で読むメソッドにする)";
const INSERTED: &str = "insert で入れた値の欄を可変で借りる (&mut x.insert(..).0) と Flux が ICE で止まる (place_ty.rs の cannot unfold in NoUnfold mode。take で取り出して後で戻す)";
const RESUMED: &str = "閉包の filter を束ねた繰り返しを閉包の all で読むと Flux が ICE で止まる (projections.rs の impossible case reached。元の並びを find と all で読む)";
const SUCCEEDED: &str = "successors の後に閉包の map を続けると Flux が ICE で止まる (projections.rs の impossible case reached。while let 文で積む)";
const RETURNED: &str = "閉包の filter を impl Iterator としてそのまま返すと Flux が ICE で止まる (projections.rs の impossible case reached。集めた Vec を返す)";
const CAPTURED: &str = "take_while の閉包で、外の値の二つの欄を読むと Flux が E0999 で止まる (infer.rs の incompatible types。欄を先に写す)";

/// Flux で検査するクレート (`[package.metadata.flux]`) に、Flux が止まる借りと閉包の形が無い。
fn flux_borrows(repo: &Repo, report: &mut Report) {
    let checked: Vec<&str> = repo.under("crates/", "/Cargo.toml").filter(|(_, text)| text.contains("[package.metadata.flux]"))
        .filter_map(|(path, _)| path.strip_suffix("Cargo.toml")).collect();
    for (path, text) in repo.under("crates/", ".rs") {
        if checked.iter().any(|root| path.strip_prefix(root).is_some_and(|rest| rest.starts_with("src/") || rest.starts_with("build"))) {
            check(path, text, report);
        }
    }
}

fn check(path: &str, text: &str, report: &mut Report) {
    let Ok(file) = report.parsed(text) else { return };
    let mut borrows = Borrows::default();
    borrows.visit_file(&file);
    for (line, why) in borrows.0 {
        report.add(path, line, why);
    }
}

#[derive(Default)]
struct Borrows(Vec<(usize, &'static str)>);

impl Borrows {
    /// 閉包の filter で終わる本体を、`impl Iterator` として返す関数を挙げる。
    fn returning(&mut self, sig: &Signature, block: &Block) {
        let opaque = matches!(&sig.output, ReturnType::Type(_, output) if matches!(&**output, Type::ImplTrait(_)));
        if opaque && let Some(Stmt::Expr(Expr::MethodCall(last), None)) = block.stmts.last() && closes(last, "filter") {
            self.0.push((last.method.span().start().line, RETURNED));
        }
    }

    /// 閉包の filter を束ねた名前を、同じ本体の中の閉包の all で読む所を挙げる。
    fn resuming(&mut self, block: &Block) {
        for (at, stmt) in block.stmts.iter().enumerate() {
            if let Stmt::Local(Local { pat: Pat::Ident(name), init: Some(init), .. }) = stmt
                && matches!(&*init.expr, Expr::MethodCall(last) if closes(last, "filter"))
            {
                let mut resumes = Resumes { name: name.ident.to_string(), lines: Vec::new() };
                block.stmts.iter().skip(at).for_each(|later| resumes.visit_stmt(later));
                self.0.extend(resumes.lines.into_iter().map(|line| (line, RESUMED)));
            }
        }
    }
}

/// 名前 `name` の繰り返しを閉包の all で読む行。
struct Resumes {
    name: String,
    lines: Vec<usize>,
}

impl<'ast> Visit<'ast> for Resumes {
    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        if closes(node, "all") && named(&node.receiver).is_some_and(|name| name == self.name) {
            self.lines.push(node.method.span().start().line);
        }
        syn::visit::visit_expr_method_call(self, node);
    }
}

/// 一つの名前だけの式の、その名前。
fn named(expr: &Expr) -> Option<String> {
    let Expr::Path(path) = expr else { return None };
    path.path.get_ident().map(ToString::to_string)
}

/// 閉包の外の値ごとの、読んだ欄。
#[derive(Default)]
struct Fields(BTreeSet<(String, String)>);

impl<'ast> Visit<'ast> for Fields {
    fn visit_expr_field(&mut self, node: &'ast ExprField) {
        if let Some(name) = named(&node.base) {
            self.0.insert((name, node.member.to_token_stream().to_string()));
        }
        syn::visit::visit_expr_field(self, node);
    }
}

/// 閉包 `closure` が、引数でも self でもない値の二つの欄を読むか。
fn captures(closure: &ExprClosure) -> bool {
    let inputs: Vec<String> = closure.inputs.iter().map(|input| input.to_token_stream().to_string()).collect();
    let mut fields = Fields::default();
    fields.visit_expr(&closure.body);
    let outer: Vec<String> = fields.0.into_iter().map(|(name, _)| name).filter(|name| name != "self" && !inputs.iter().any(|input| input.contains(name.as_str()))).collect();
    outer.iter().zip(outer.iter().skip(1)).any(|(name, next)| name == next)
}

impl<'ast> Visit<'ast> for Borrows {
    fn visit_item_fn(&mut self, node: &'ast ItemFn) {
        self.returning(&node.sig, &node.block);
        syn::visit::visit_item_fn(self, node);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast ImplItemFn) {
        self.returning(&node.sig, &node.block);
        syn::visit::visit_impl_item_fn(self, node);
    }

    fn visit_block(&mut self, node: &'ast Block) {
        self.resuming(node);
        syn::visit::visit_block(self, node);
    }

    fn visit_expr_if(&mut self, node: &'ast ExprIf) {
        if node.else_branch.is_none() {
            for stmt in &node.then_branch.stmts {
                if let Stmt::Expr(Expr::MethodCall(call), Some(_)) = stmt
                    && let Some(name) = named(&call.receiver).filter(|name| name != "self")
                    && call.args.iter().any(|arg| matches!(arg, Expr::Field(field) if named(&field.base).as_ref() == Some(&name)))
                {
                    self.0.push((call.method.span().start().line, READ));
                }
            }
        }
        syn::visit::visit_expr_if(self, node);
    }

    fn visit_expr_reference(&mut self, node: &'ast ExprReference) {
        if node.mutability.is_some()
            && let Expr::Field(field) = &*node.expr
            && matches!(&*field.base, Expr::MethodCall(call) if call.method == "insert")
        {
            self.0.push((node.and_token.span.start().line, INSERTED));
        }
        syn::visit::visit_expr_reference(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        if closes(node, "map") && matches!(&*node.receiver, Expr::Call(call) if matches!(&*call.func, Expr::Path(path) if path.path.segments.last().is_some_and(|last| last.ident == "successors"))) {
            self.0.push((node.method.span().start().line, SUCCEEDED));
        }
        if node.method == "take_while" && matches!(node.args.first(), Some(Expr::Closure(closure)) if captures(closure)) {
            self.0.push((node.method.span().start().line, CAPTURED));
        }
        syn::visit::visit_expr_method_call(self, node);
    }
}

const READS: &str = "
fn sided(pen: &Pen, points: [Way; 4], sides: bool) -> Rails {
    let mut rails = Rails::new(pen);
    for point in points {
        if sides {
            rails.extend(pen, point, rails.aim);
        }
        rails.corner(pen);
    }
    rails
}
";

const INSERTS: &str = "
fn held(rails: &mut Option<(Rails, bool)>, pen: &Pen) {
    let held = match rails {
        Some((held, _)) => held,
        None => &mut rails.insert((Rails::new(pen), true)).0,
    };
    held.corner(pen);
}
";

const RESUMES: &str = "
fn diagonal(points: &[[i32; 2]], most: i32) -> bool {
    let mut far = points.iter().filter(|point| point.iter().any(|at| *at >= most));
    far.next().is_some_and(|first| far.all(|point| point == first))
}
";

const SUCCEEDS: &str = "
fn runs(marks: &[bool]) -> Vec<usize> {
    core::iter::successors(stretch(marks, 0), |[_, to]| stretch(marks, *to)).map(|[from, to]| to - from).collect()
}
";

const RETURNS: &str = "
impl Outline {
    fn filled(&self) -> impl Iterator<Item = &Contour> {
        self.contours.iter().filter(|contour| contour.filled)
    }
}
";

const CAPTURES: &str = "
fn closing(edges: &[Edge], span: &Span) -> usize {
    edges.iter().take_while(|edge| edge.to == span.to && (edge.curved || span.joins)).count()
}
";

/// 自己試験: つぶれた長方形の辺を、今の向きを読みながら足す。
fn reading(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d2d1/dashed.rs", READS);
}

/// 自己試験: 縁を、初めの線で入れて借りる。
fn inserting(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d2d1/widen.rs", INSERTS);
}

/// 自己試験: 遠い点の残りを、束ねた繰り返しの all で比べる。
fn resuming(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d2d1/strip.rs", RESUMES);
}

/// 自己試験: 続けて引く線の並びを、successors と map で作る。
fn succeeding(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d2d1/marks.rs", SUCCEEDS);
}

/// 自己試験: 塗る輪郭の並びを、filter のまま返す。
fn returning(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d2d1/figure.rs", RETURNS);
}

/// 自己試験: 輪郭の端の長さの無い線を、点の二つの欄を読む閉包で数える。
fn capturing(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d2d1/dashed.rs", CAPTURES);
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "flux-borrows",
    kind: crate::Kind::Structure,
    about: "篩型の検査器 (Flux) で検査するクレートに、Flux が止まる借りと閉包の形 (条件の中で self でない値の欄を読みながら同じ値を可変で借りる呼び出し、insert で入れた値の欄の可変の借り、束ねた filter を読む all、successors の後の map、そのまま返す filter、外の値の二つの欄を読む take_while) を書かない",
    check: flux_borrows,
    breaks: &[reading, inserting, resuming, succeeding, returning, capturing],
};

#[cfg(test)]
mod tests {
    use super::{CAPTURES, INSERTS, READS, RESUMES, RETURNS, SUCCEEDS, check};
    use crate::Report;

    fn count(text: &str) -> usize {
        let mut report = Report::new("flux-borrows");
        check("sample.rs", text, &mut report);
        report.findings.len()
    }

    /// 六つの形 (Flux で一つずつ確かめた形) を見つけ、書き換えた形は見つけない。
    #[test]
    fn each_stopping_borrow_is_found_and_its_rewrite_is_not() {
        for (text, from, to) in [
            (READS, "rails.extend(pen, point, rails.aim);", "rails.straight(pen, point);"),
            (INSERTS, "&mut rails.insert((Rails::new(pen), true)).0", "return"),
            (RESUMES, "far.next().is_some_and(|first| far.all(|point| point == first))", "far.next().is_some()"),
            (SUCCEEDS, ".map(|[from, to]| to - from).collect()", ".count()"),
            (RETURNS, "impl Iterator<Item = &Contour> {\n        self.contours.iter().filter(|contour| contour.filled)", "Vec<&Contour> {\n        self.contours.iter().filter(|contour| contour.filled).collect()"),
            (CAPTURES, "span.joins", "joins"),
        ] {
            assert_eq!(count(text), 1, "{text}");
            assert_eq!(count(&text.replace(from, to)), 0, "{to}");
        }
    }
}

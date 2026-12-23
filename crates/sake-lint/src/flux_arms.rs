//! 規則 flux-arms: 篩型の検査器 (Flux) が match の腕の合流で止まる形。中身を持つ列挙子の match の二つの腕を for 文だけにする、for 文だけの腕の一つで array_windows を回す、欄の中身を可変で借りる腕と同じ値の別の欄を使う腕を並べる、列挙子の中身を捨てる条件付きの腕・束ねる腕・何でも受ける条件付きの腕を並べる。

use quote::ToTokens;
use syn::visit::Visit;
use syn::{Block, Expr, ExprField, ExprIf, ExprMatch, Pat, PatIdent, Stmt};

use crate::{Report, Repo, Rule};

const LOOPS: &str = "中身を持つ列挙子 (Option・Result の他) の match か if let の二つの腕を for 文だけにすると Flux が ICE で止まる (infer.rs の impossible case reached。腕ごとの繰り返しを関数に分ける)";
const WINDOWS: &str = "match の二つの腕を for 文だけにし、その一つで array_windows を回すと Flux が ICE で止まる (infer.rs の impossible case reached。腕では並びだけを作り、match の外で回す)";
const LENDS: &str = "match の腕で欄の中身を可変で借り、別の腕で同じ値の別の欄を使うと Flux が止まる (error jumping to join point。as_mut().unwrap_or(..) で一つの借りにするか、if let で return する)";
const GUARDS: &str = "同じ列挙子の中身を捨てる条件付きの腕と束ねる腕に、何でも受ける条件付きの腕 (`_ if ..`) を続けると Flux が ICE で止まる (type_env.rs の unexpected types。if let と if で分ける)";

/// Flux が確かめるファイルごとに `check` を呼ぶ。sake の build script (build.rs と build/ 以下) も Flux が確かめる。
pub(crate) fn each_checked(repo: &Repo, report: &mut Report, check: fn(&str, &str, &mut Report)) {
    for (path, text) in repo.under("crates/", ".rs") {
        let checked = path.contains("/src/") || path.starts_with("crates/sake/build");
        if checked && !path.starts_with("crates/sake-lint/") {
            check(path, text, report);
        }
    }
}

/// 製品のクレートに、Flux が腕の合流で止まる match が無い。
fn flux_arms(repo: &Repo, report: &mut Report) {
    each_checked(repo, report, check);
}

fn check(path: &str, text: &str, report: &mut Report) {
    let Ok(file) = report.parsed(text) else { return };
    let mut arms = Arms::default();
    arms.visit_file(&file);
    for (line, why) in arms.0 {
        report.add(path, line, why);
    }
}

/// for 文だけの並びか。
const fn loops(block: &Block) -> bool {
    matches!(block.stmts.as_slice(), [Stmt::Expr(Expr::ForLoop(_), _)])
}

/// 中身が for 文だけの式か。
const fn looping(body: &Expr) -> bool {
    matches!(body, Expr::Block(body) if loops(&body.block))
}

/// `array_windows` を回す for 文だけの式か。
fn slides(body: &Expr) -> bool {
    let Expr::Block(body) = body else { return false };
    matches!(body.block.stmts.as_slice(), [Stmt::Expr(Expr::ForLoop(each), _)] if matches!(&*each.expr, Expr::MethodCall(call) if call.method == "array_windows"))
}

/// Option と Result の他の、中身を持つ列挙子の型紙か。
fn carries(pat: &Pat) -> bool {
    let (Pat::TupleStruct(syn::PatTupleStruct { path, .. }) | Pat::Struct(syn::PatStruct { path, .. })) = pat else { return false };
    !["Some", "Ok", "Err"].iter().any(|name| path.is_ident(name))
}

/// 列挙子の型紙の道と、中身を一つ捨てる (`_`) か名前に束ねるか。
fn payload(pat: &Pat) -> Option<(String, bool)> {
    let Pat::TupleStruct(tuple) = pat else { return None };
    let bound = match tuple.elems.first()? {
        Pat::Wild(_) => false,
        Pat::Ident(_) => true,
        _ => return None,
    };
    Some((tuple.path.to_token_stream().to_string(), bound))
}

/// 中身を捨てる条件付きの腕、同じ列挙子の中身を束ねる腕、何でも受ける条件付きの腕の順に並ぶ match か。
fn guarded(node: &ExprMatch) -> bool {
    let mut dropped: Vec<String> = Vec::new();
    let mut bound = false;
    for arm in &node.arms {
        let guard = arm.guard.is_some();
        if bound && guard && matches!(arm.pat, Pat::Wild(_)) {
            return true;
        }
        match payload(&arm.pat) {
            Some((path, false)) if guard => dropped.push(path),
            Some((path, true)) => bound |= dropped.contains(&path),
            _ => {}
        }
    }
    false
}

/// 型紙の中の `ref mut` の名前。
#[derive(Default)]
struct RefMut(bool);

impl<'ast> Visit<'ast> for RefMut {
    fn visit_pat_ident(&mut self, node: &'ast PatIdent) {
        self.0 |= node.by_ref.is_some() && node.mutability.is_some();
    }
}

/// 可変で借りる欄。`&mut 値.欄` か、腕に `ref mut` のある `値.欄`。
fn lent(node: &ExprMatch) -> Option<&ExprField> {
    if let Expr::Reference(reference) = &*node.expr {
        let Expr::Field(field) = &*reference.expr else { return None };
        return reference.mutability.is_some().then_some(field);
    }
    let Expr::Field(field) = &*node.expr else { return None };
    let mut found = RefMut::default();
    for arm in &node.arms {
        found.visit_pat(&arm.pat);
    }
    found.0.then_some(field)
}

/// `field` と同じ値の、別の欄を使うか。
struct Sibling<'a> {
    field: &'a ExprField,
    found: bool,
}

impl<'ast> Visit<'ast> for Sibling<'_> {
    fn visit_expr_field(&mut self, node: &'ast ExprField) {
        let same = node.base.to_token_stream().to_string() == self.field.base.to_token_stream().to_string();
        self.found |= same && node.member != self.field.member;
        syn::visit::visit_expr_field(self, node);
    }
}

/// 止まる match の行と理由。
#[derive(Default)]
struct Arms(Vec<(usize, &'static str)>);

impl<'ast> Visit<'ast> for Arms {
    fn visit_expr_match(&mut self, node: &'ast ExprMatch) {
        let line = node.match_token.span.start().line;
        if node.arms.iter().filter(|arm| looping(&arm.body)).count() > 1 {
            if node.arms.iter().any(|arm| carries(&arm.pat)) {
                self.0.push((line, LOOPS));
            } else if node.arms.iter().any(|arm| slides(&arm.body)) {
                self.0.push((line, WINDOWS));
            }
        }
        if guarded(node) {
            self.0.push((line, GUARDS));
        }
        if let Some(field) = lent(node) {
            let mut sibling = Sibling { field, found: false };
            for arm in &node.arms {
                sibling.visit_expr(&arm.body);
            }
            if sibling.found {
                self.0.push((line, LENDS));
            }
        }
        syn::visit::visit_expr_match(self, node);
    }

    fn visit_expr_if(&mut self, node: &'ast ExprIf) {
        if let (Expr::Let(known), Some((_, other))) = (&*node.cond, &node.else_branch)
            && carries(&known.pat)
            && loops(&node.then_branch)
            && looping(other)
        {
            self.0.push((node.if_token.span.start().line, LOOPS));
        }
        syn::visit::visit_expr_if(self, node);
    }
}

const LOOPED: &str = "
fn captured(scope: Scope, values: &Values, state: &State) -> Values {
    let mut now = Values::new();
    match scope {
        Scope::Recorded => {
            for key in values.keys() {
                now.insert(*key, Vec::new());
            }
        }
        Scope::Kind(_) => {
            for (key, words) in &state.values {
                now.insert(*key, words.clone());
            }
        }
    }
    now
}
";

const LENT: &str = "
fn put(state: &mut State, key: Key, words: Vec<u32>) -> Option<Vec<u32>> {
    match state.recording {
        Some(ref mut values) => values.insert(key, words),
        None => state.values.insert(key, words),
    }
}
";

const SLID: &str = "
fn edges(shape: Shape, order: &[usize], placed: &mut [Vertex]) {
    match shape {
        Shape::Lines => {
            for ends in order.as_chunks::<2>().0 {
                edge(placed, *ends);
            }
        }
        Shape::LineStrip => {
            for ends in order.array_windows::<2>() {
                edge(placed, *ends);
            }
        }
        Shape::Points => {}
    }
}
";

const GUARDED: &str = "
fn word(class: &Class, field: Field, reads_atom: bool) -> Result<u32, Error> {
    match field {
        Field::Extra(_) if class.instance == 0 => Err(Error::Other),
        Field::Extra(offset) => class.word(offset),
        _ if reads_atom => Ok(class.atom),
        Field::Atom | Field::Outside => Err(Error::Index),
    }
}
";

/// 自己試験: 状態の塊の種類ごとの覚え方を、一つの match の、for 文だけの腕で書く。
fn looped(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3d8/block.rs", LOOPED);
}

/// 自己試験: 状態の値の置き先を、記録中の塊を可変で借りる腕で選ぶ。
fn lending(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3d8/state.rs", LENT);
}

/// 自己試験: 線の形ごとの頂点の組を、腕の中で回す。
fn sliding(repo: &mut Repo) {
    repo.append("crates/sake/src/win/fixed3d/draw.rs", SLID);
}

/// 自己試験: クラスの語の番号を、中身を捨てる腕・束ねる腕・何でも受ける条件付きの腕で分ける。
fn guarding(repo: &mut Repo) {
    repo.append("crates/sake/src/win/user32/classlong.rs", GUARDED);
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "flux-arms",
    kind: crate::Kind::Structure,
    about: "製品のクレートに、篩型の検査器 (Flux) が腕の合流で止まる match (中身を持つ列挙子の match の二つの腕を for 文だけにする、for 文だけの腕の一つで array_windows を回す、欄の中身を可変で借りる腕と同じ値の別の欄を使う腕を並べる) を書かない",
    check: flux_arms,
    breaks: &[looped, sliding, lending, guarding],
};

#[cfg(test)]
mod tests {
    use super::{GUARDED, LENT, LOOPED, SLID, check};
    use crate::Report;

    fn count(text: &str) -> usize {
        let mut report = Report::new("flux-arms");
        check("sample.rs", text, &mut report);
        report.findings.len()
    }

    /// for 文だけの二つの腕で止まるのは、中身を持つ列挙子のときだけ (Flux で一つずつ確かめた形)。
    #[test]
    fn loops_in_two_arms_are_found_only_for_a_variant_with_a_payload() {
        assert_eq!(count(LOOPED), 1);
        for (from, to, found) in [
            ("Scope::Kind(_)", "Scope::Kind { .. }", 1),
            ("Scope::Kind(_)", "Scope::Kind", 0),
            ("Scope::Kind(_)", "Some(_)", 0),
            ("            for key in", "            now.clear();\n            for key in", 0),
            ("            for key in values.keys() {\n                now.insert(*key, Vec::new());\n            }\n", "            recorded(values);\n", 0),
        ] {
            assert_eq!(count(&LOOPED.replace(from, to)), found, "{from} -> {to}");
        }
        let choice = |pat: &str| format!("fn f() {{ if let {pat} = s {{ for k in v {{ g(k); }} }} else {{ for k in v {{ g(k); }} }} }}");
        assert_eq!(count(&choice("Scope::Kind(_)")), 1);
        assert_eq!(count(&choice("Some(_)")), 0);
    }

    /// 中身の無い列挙子の for 文だけの二つの腕で止まるのは、一つが array_windows を回すときだけ (Flux で一つずつ確かめた形)。
    #[test]
    fn loops_over_windows_in_one_of_two_arms_are_found() {
        assert_eq!(count(SLID), 1);
        for (from, to, found) in [("order.array_windows::<2>()", "order.as_chunks::<2>().0.iter().rev()", 0), ("            for ends in order.as_chunks", "            clear(placed);\n            for ends in order.as_chunks", 0)] {
            assert_eq!(count(&SLID.replace(from, to)), found, "{from} -> {to}");
        }
    }

    /// 腕の借りで止まるのは、可変で借りた欄と同じ値の別の欄を他の腕で使うときだけ (Flux で一つずつ確かめた形)。
    #[test]
    fn a_borrowed_payload_is_found_only_next_to_a_sibling_field() {
        assert_eq!(count(LENT), 1);
        for (from, to, found) in [
            ("match state.recording {\n        Some(ref mut values)", "match &mut state.recording {\n        Some(values)", 1),
            ("None => state.values.insert(key, words)", "None => None", 0),
            ("ref mut values", "values", 0),
        ] {
            assert_eq!(count(&LENT.replace(from, to)), found, "{from} -> {to}");
        }
    }

    /// 条件付きの腕で止まるのは、同じ列挙子の中身を捨てる腕と束ねる腕の後に、何でも受ける条件付きの腕が続くときだけ。
    #[test]
    fn a_guarded_catch_all_is_found_only_after_a_dropped_and_a_bound_payload() {
        assert_eq!(count(GUARDED), 1);
        for (from, to) in [("Field::Extra(_) if class.instance == 0", "Field::Other(_) if class.instance == 0"), ("Field::Extra(offset) => class.word(offset)", "Field::Extra(_) => class.first()"), ("_ if reads_atom", "Field::Other if reads_atom")] {
            assert_eq!(count(&GUARDED.replace(from, to)), 0, "{from} -> {to}");
        }
    }
}

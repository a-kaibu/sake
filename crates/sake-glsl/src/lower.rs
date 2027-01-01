//! 利用者の関数の呼び出しを、式の外の文にする。
//!
//! 翻訳器は (Windows の翻訳器と同じく) 繰り返しのある関数の後の答えを持つ関数を断るので、利用者の関数は
//! 全て `void` にして、答えを最後の引数 [`GIVEN`] に置く。式の中の呼び出しは、先に文にして変数に受ける。
//! `&&`、`||`、`?:` の片方の呼び出しは `if` の中に置く (HLSL は両方を計算する)。

use crate::algebra::Operator;
use crate::kind::Kind;
use crate::tree::{Expr, Node, Place, Statement};

/// 答えを置く引数の名前。利用者の名前の書き方と重ならない。
pub(crate) const GIVEN: &str = "given";

/// 式が利用者の関数を呼ぶか。
pub(crate) fn invokes(value: &Expr) -> bool {
    match &value.node {
        Node::Invoke(..) => true,
        Node::Literal(_) | Node::Name(_) => false,
        Node::Build(parts) | Node::Call(_, parts) | Node::Columns(parts) | Node::Componentwise(parts) => parts.iter().any(invokes),
        Node::Element(_, one) | Node::Pick(one, _) | Node::Negate(one) | Node::Not(one) => invokes(one),
        Node::Sample(_, one, level) => invokes(one) || level.as_deref().is_some_and(invokes),
        Node::Binary(_, left, right) => invokes(left) || invokes(right),
        Node::Select(condition, then, other) => invokes(condition) || invokes(then) || invokes(other),
    }
}

/// 足した文と、足した変数の数。
#[derive(Default)]
struct Lowering {
    out: Vec<Statement>,
    made: usize,
}

impl Lowering {
    /// 新しい変数を宣言して、その名前を返す。
    fn fresh(&mut self, kind: Kind) -> String {
        let name = format!("t{}", self.made);
        self.made = self.made.saturating_add(1);
        self.out.push(Statement::Declare(name.clone(), kind, None));
        name
    }

    /// 後ろの呼び出しが書き換える前の値を、変数に取っておく。
    fn kept(&mut self, value: Expr) -> Expr {
        if matches!(value.node, Node::Literal(_)) {
            return value;
        }
        let kind = value.kind;
        let name = self.fresh(kind);
        self.out.push(Statement::Assign(Place::whole(name.clone(), kind), value));
        Expr { node: Node::Name(name), kind }
    }

    /// `condition` で片方だけを計算した値を持つ変数。
    fn select(&mut self, condition: Expr, then: Expr, other: Expr) -> Expr {
        let kind = then.kind;
        let name = self.fresh(kind);
        let branches = [then, other].map(|value| {
            let outer = core::mem::take(&mut self.out);
            let value = self.expr(value);
            self.out.push(Statement::Assign(Place::whole(name.clone(), kind), value));
            core::mem::replace(&mut self.out, outer)
        });
        let [then, other] = branches;
        self.out.push(Statement::If(condition, then, other));
        Expr { node: Node::Name(name), kind }
    }

    /// 左から順に計算する式の並び。`written` の番号の式は書き込み先なので、そのままにする。
    fn list(&mut self, parts: Vec<Expr>, written: &[bool]) -> Vec<Expr> {
        let last = parts.iter().rposition(invokes);
        let mut out = Vec::new();
        for (at, part) in parts.into_iter().enumerate() {
            let value = self.expr(part);
            let target = written.get(at) == Some(&true);
            let before = last.is_some_and(|last| at < last);
            out.push(if before && !target { self.kept(value) } else { value });
        }
        out
    }

    /// 同じく、二つの式。
    fn both(&mut self, left: Expr, right: Expr) -> (Expr, Expr) {
        let later = invokes(&right);
        let left = self.expr(left);
        let left = if later { self.kept(left) } else { left };
        (left, self.expr(right))
    }

    /// 式。呼び出しは先に文にする。
    fn expr(&mut self, value: Expr) -> Expr {
        let Expr { node, kind } = value;
        let node = match node {
            Node::Binary(operator @ (Operator::And | Operator::Or), left, right) if invokes(&right) => {
                let left = self.expr(*left);
                let known = Expr { node: Node::Literal(if operator == Operator::And { b"false".to_vec() } else { b"true".to_vec() }), kind: Kind::Bool };
                return if operator == Operator::And { self.select(left, *right, known) } else { self.select(left, known, *right) };
            }
            Node::Select(condition, then, other) if invokes(&then) || invokes(&other) => {
                let condition = self.expr(*condition);
                return self.select(condition, *then, *other);
            }
            Node::Invoke(name, parts, written) => {
                let mut parts = self.list(parts, &written);
                let given = self.fresh(kind);
                parts.push(Expr { node: Node::Name(given.clone()), kind });
                self.out.push(Statement::Invoke(name, parts, written, None));
                Node::Name(given)
            }
            Node::Binary(operator, left, right) => {
                let (left, right) = self.both(*left, *right);
                Node::Binary(operator, Box::new(left), Box::new(right))
            }
            Node::Select(condition, then, other) => Node::Select(Box::new(self.expr(*condition)), Box::new(self.expr(*then)), Box::new(self.expr(*other))),
            Node::Sample(name, at, None) => Node::Sample(name, Box::new(self.expr(*at)), None),
            Node::Sample(name, at, Some(level)) => {
                let (at, level) = self.both(*at, *level);
                Node::Sample(name, Box::new(at), Some(Box::new(level)))
            }
            Node::Element(array, index) => Node::Element(array, Box::new(self.expr(*index))),
            Node::Pick(one, letters) => Node::Pick(Box::new(self.expr(*one)), letters),
            Node::Negate(one) => Node::Negate(Box::new(self.expr(*one))),
            Node::Not(one) => Node::Not(Box::new(self.expr(*one))),
            Node::Build(parts) => Node::Build(self.list(parts, &[])),
            Node::Call(name, parts) => Node::Call(name, self.list(parts, &[])),
            Node::Columns(parts) => Node::Columns(self.list(parts, &[])),
            Node::Componentwise(parts) => Node::Componentwise(self.list(parts, &[])),
            Node::Literal(text) => Node::Literal(text),
            Node::Name(text) => Node::Name(text),
        };
        Expr { node, kind }
    }

    /// 文の並び。
    fn statements(&mut self, statements: Vec<Statement>) -> Vec<Statement> {
        let outer = core::mem::take(&mut self.out);
        for statement in statements {
            let lowered = match statement {
                Statement::Declare(name, kind, value) => Statement::Declare(name, kind, value.map(|value| self.expr(value))),
                Statement::Array(name, kind, length) => Statement::Array(name, kind, length),
                Statement::Assign(target, value) => Statement::Assign(target, self.expr(value)),
                Statement::Return(Some(value)) => {
                    let value = self.expr(value);
                    self.out.push(Statement::Assign(Place::whole(GIVEN.to_owned(), value.kind), value));
                    Statement::Return(None)
                }
                Statement::Return(None) => Statement::Return(None),
                Statement::Invoke(name, parts, written, result) => {
                    let mut parts = self.list(parts, &written);
                    // 使わない答えも、置く所は要る。
                    if let Some(kind) = result {
                        let given = self.fresh(kind);
                        parts.push(Expr { node: Node::Name(given), kind });
                    }
                    Statement::Invoke(name, parts, written, None)
                }
                Statement::Block(inner) => Statement::Block(self.statements(inner)),
                Statement::If(condition, then, other) => {
                    let condition = self.expr(condition);
                    Statement::If(condition, self.statements(then), self.statements(other))
                }
                Statement::Loop(inner) => Statement::Loop(self.statements(inner)),
                Statement::Discard => Statement::Discard,
                Statement::Break => Statement::Break,
                Statement::Continue => Statement::Continue,
            };
            self.out.push(lowered);
        }
        core::mem::replace(&mut self.out, outer)
    }
}

/// 中身の文の並びを書き直す。足す変数の名前 `t0` などは、利用者の名前の書き方と重ならない。
pub(crate) fn lowered(statements: Vec<Statement>) -> Vec<Statement> {
    Lowering::default().statements(statements)
}

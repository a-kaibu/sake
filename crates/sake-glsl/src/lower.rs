//! 片方しか計算しない所 (`&&`、`||`、`?:`) にある利用者の関数の呼び出しを、`if` の文にする。
//! HLSL は両方を計算するので、式のままでは呼び出しの書き込みが余分に起こる。

use crate::kind::{Kind, Operator};
use crate::tree::{Expr, Node, Statement};

/// 式が利用者の関数を呼ぶか。
fn invokes(value: &Expr) -> bool {
    match &value.node {
        Node::Invoke(..) => true,
        Node::Literal(_) | Node::Name(_) => false,
        Node::Build(parts) | Node::Call(_, parts) | Node::Columns(parts) | Node::Componentwise(parts) => parts.iter().any(invokes),
        Node::Pick(one, _) | Node::Negate(one) | Node::Not(one) => invokes(one),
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
    /// `condition` で片方だけを計算した値を持つ変数。
    fn select(&mut self, condition: Expr, then: Expr, other: Expr) -> Expr {
        let kind = then.kind;
        let name = format!("t{}", self.made);
        self.made = self.made.saturating_add(1);
        self.out.push(Statement::Declare(name.clone(), kind, None));
        let branches = [then, other].map(|value| {
            let outer = core::mem::take(&mut self.out);
            let value = self.expr(value);
            self.out.push(Statement::Assign(name.clone(), value));
            core::mem::replace(&mut self.out, outer)
        });
        let [then, other] = branches;
        self.out.push(Statement::If(condition, then, other));
        Expr { node: Node::Name(name), kind }
    }

    /// 式の並び。
    fn list(&mut self, parts: Vec<Expr>) -> Vec<Expr> {
        let mut out = Vec::new();
        for part in parts {
            out.push(self.expr(part));
        }
        out
    }

    /// 式。片方だけの呼び出しは、先に文にする。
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
            Node::Binary(operator, left, right) => Node::Binary(operator, Box::new(self.expr(*left)), Box::new(self.expr(*right))),
            Node::Select(condition, then, other) => Node::Select(Box::new(self.expr(*condition)), Box::new(self.expr(*then)), Box::new(self.expr(*other))),
            Node::Pick(one, letters) => Node::Pick(Box::new(self.expr(*one)), letters),
            Node::Negate(one) => Node::Negate(Box::new(self.expr(*one))),
            Node::Not(one) => Node::Not(Box::new(self.expr(*one))),
            Node::Build(parts) => Node::Build(self.list(parts)),
            Node::Call(name, parts) => Node::Call(name, self.list(parts)),
            Node::Invoke(name, parts) => Node::Invoke(name, self.list(parts)),
            Node::Columns(parts) => Node::Columns(self.list(parts)),
            Node::Componentwise(parts) => Node::Componentwise(self.list(parts)),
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
                Statement::Assign(target, value) => Statement::Assign(target, self.expr(value)),
                Statement::Return(value) => Statement::Return(value.map(|value| self.expr(value))),
                Statement::Invoke(name, parts) => Statement::Invoke(name, self.list(parts)),
                Statement::Block(inner) => Statement::Block(self.statements(inner)),
                Statement::If(condition, then, other) => {
                    let condition = self.expr(condition);
                    Statement::If(condition, self.statements(then), self.statements(other))
                }
                Statement::Discard => Statement::Discard,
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

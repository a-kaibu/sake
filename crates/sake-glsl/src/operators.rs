//! 二つの値の演算と `?:`。弱い順に読む。

use crate::Refused;
use crate::expression::DEPTH;
use crate::kind::{Kind, Operator, Sides};
use crate::parse::Parser;
use crate::tokens::{Token, Version};
use crate::tree::{Expr, Node};

/// 強い順の、同じ強さの演算の組。
const LEVELS: [&[(&[u8], Operator)]; 7] = [
    &[(b"*", Operator::Multiply), (b"/", Operator::Divide)],
    &[(b"+", Operator::Add), (b"-", Operator::Subtract)],
    &[(b"<", Operator::Less), (b">", Operator::Greater), (b"<=", Operator::LessEqual), (b">=", Operator::GreaterEqual)],
    &[(b"==", Operator::Equal), (b"!=", Operator::NotEqual)],
    &[(b"&&", Operator::And)],
    &[(b"^^", Operator::Xor)],
    &[(b"||", Operator::Or)],
];

impl Parser {
    /// 二つの値の演算。型が合わなければコンパイルに失敗する。
    pub(crate) fn combined(&self, operator: Operator, left: Expr, right: Expr) -> Result<Expr, Refused> {
        let mixed = (left.kind == Kind::Int && right.kind != Kind::Int) || (right.kind == Kind::Int && left.kind != Kind::Int);
        if mixed && self.version == Version::V110 {
            return Err(Refused::Invalid);
        }
        let kind = operator.result(Sides { left: left.kind, right: right.kind }.promoted()).ok_or(Refused::Invalid)?;
        // 比べる両辺は、HLSL でも小数にする。
        let compared = kind == Kind::Bool && mixed;
        let left = if compared { floating(left) } else { left };
        let right = if compared { floating(right) } else { right };
        Ok(Expr { node: Node::Binary(operator, Box::new(left), Box::new(right)), kind })
    }

    /// `level` 番の強さまでの演算の並び。
    fn chain(&mut self, depth: u8, level: usize) -> Result<Expr, Refused> {
        let Some(below) = level.checked_sub(1) else { return self.postfix(depth) };
        let operators = LEVELS.get(below).copied().ok_or(Refused::Syntax)?;
        let mut value = self.chain(depth, below)?;
        let mut left = depth;
        while let Some(&(_, operator)) = operators.iter().find(|(mark, _)| self.eat(mark)) {
            left = left.checked_sub(1).ok_or(Refused::Syntax)?;
            let right = self.chain(depth, below)?;
            value = self.combined(operator, value, right)?;
        }
        // `%` は 1.30 から。
        if level == 1 && matches!(self.peek(), Some(Token::Mark(mark)) if mark == b"%") {
            return Err(Refused::Invalid);
        }
        Ok(value)
    }

    /// `?:` を含む式。
    pub(crate) fn ternary(&mut self, depth: u8) -> Result<Expr, Refused> {
        let condition = self.chain(depth, LEVELS.len())?;
        if !self.eat(b"?") {
            return Ok(condition);
        }
        let depth = depth.checked_sub(1).ok_or(Refused::Syntax)?;
        let then = self.ternary(depth)?;
        self.expect(b":")?;
        let other = self.ternary(depth)?;
        let sides = Sides { left: then.kind, right: other.kind };
        let mixed = then.kind != other.kind && self.version == Version::V120;
        let sides = if mixed { sides.promoted() } else { sides };
        if condition.kind != Kind::Bool || sides.left != sides.right {
            return Err(Refused::Invalid);
        }
        let then = if mixed { floating(then) } else { then };
        let other = if mixed { floating(other) } else { other };
        Ok(Expr { kind: then.kind, node: Node::Select(Box::new(condition), Box::new(then), Box::new(other)) })
    }

    /// 式。
    pub(crate) fn expression(&mut self) -> Result<Expr, Refused> {
        self.ternary(DEPTH)
    }
}

/// `int` の値は `float` にする。
fn floating(value: Expr) -> Expr {
    if value.kind == Kind::Int { Expr { node: Node::Build(vec![value]), kind: Kind::Float } } else { value }
}

//! 構造体を引数と答えにする関数。引数は欄ごとの引数に分け、答えは欄ごとの書き込み先の引数にする。

use super::Spec;
use crate::Refused;
use crate::functions::Argument;
use crate::kind::Kind;
use crate::parse::Parser;
use crate::tokens::Token;
use crate::tree::{Expr, Node, Parameter, Passing, Statement, Variable};

/// 答えの欄の引数の名前。利用者の名前に `.` は無いので重ならない。
fn given(at: usize) -> Vec<u8> {
    format!("given.{at}").into_bytes()
}

impl Parser {
    /// 型 `id` の引数 `name` を欄ごとの引数にする。
    pub(crate) fn record_parameter(&mut self, id: usize, passing: Passing, constant: bool) -> Result<Vec<Parameter>, Refused> {
        let name = self.declared(Kind::Float)?.name;
        let mut cells = Vec::new();
        self.cells(id, &name, &mut cells)?;
        self.declare_record(name, id, None);
        cells.into_iter().map(|cell| {
            // 配列の欄の写しは読まない。
            if cell.length.is_some() {
                return Err(Refused::Syntax);
            }
            let variable = Variable { name: cell.name, kind: cell.kind, length: None };
            self.declare(variable.clone(), constant);
            Ok(Parameter { passing, variable })
        }).collect()
    }

    /// 型 `id` の答えを置く、書き込み先の引数。
    pub(crate) fn record_outputs(&self, id: usize) -> Result<Vec<Parameter>, Refused> {
        let mut cells = Vec::new();
        self.cells(id, b"", &mut cells)?;
        cells.into_iter().enumerate().map(|(at, cell)| {
            if cell.length.is_some() {
                return Err(Refused::Syntax);
            }
            Ok(Parameter { passing: Passing::Out, variable: Variable { name: given(at), kind: cell.kind, length: None } })
        }).collect()
    }

    /// 呼び出しの引数の一つ。構造体の名前か組み立ては、欄の値の並びになる。
    pub(crate) fn argument(&mut self, depth: u8) -> Result<Argument, Refused> {
        let word = match self.peek() {
            Some(Token::Word(word)) => word.clone(),
            _ => return Ok(Argument::Plain(self.ternary(depth)?)),
        };
        let start = self.at;
        if self.instance(&word).is_some() {
            self.at = self.at.saturating_add(1);
            if let super::Member::Whole(_, held, _) = self.member(&word)? {
                self.at = start;
                let values = self.record_value(held)?;
                return Ok(Argument::Record(held, values, true));
            }
        } else if let Some(id) = self.record_named(&word) {
            let values = self.record_value(id)?;
            return Ok(Argument::Record(id, values, false));
        }
        self.at = start;
        Ok(Argument::Plain(self.ternary(depth)?))
    }

    /// 全体の値を置く所の値。構造体を返す関数の呼び出しは、ここでだけ読む。呼び出しは `out` に足す。
    pub(crate) fn record_given(&mut self, id: usize, out: &mut Vec<Statement>) -> Result<Vec<Expr>, Refused> {
        let word = match self.peek() {
            Some(Token::Word(word)) if self.calls_function(word) => word.clone(),
            _ => return self.record_value(id),
        };
        self.at = self.at.saturating_add(1);
        let invocation = self.invocation_of(&word, crate::expression::DEPTH)?;
        if invocation.record != Some(id) {
            return Err(Refused::Invalid);
        }
        Ok(self.invoked(invocation, out))
    }

    /// 構造体を返す呼び出しの文を足して、答えを受ける変数の値を返す。
    pub(crate) fn invoked(&mut self, invocation: crate::functions::Invocation, out: &mut Vec<Statement>) -> Vec<Expr> {
        let mut arguments = invocation.arguments;
        let mut values = Vec::new();
        for kind in invocation.receivers {
            let name = format!("made{}", self.made);
            self.made = self.made.saturating_add(1);
            out.push(Statement::Declare(name.clone(), kind, None));
            let value = Expr { node: Node::Name(name), kind };
            arguments.push(value.clone());
            values.push(value);
        }
        out.push(Statement::Invoke(invocation.called, arguments, invocation.written, invocation.gives));
        values
    }

    /// 構造体を返す関数の `return` の後。答えの欄を書き込み先に置いて戻る。
    pub(crate) fn record_returned(&mut self, id: usize, out: &mut Vec<Statement>) -> Result<Statement, Refused> {
        let values = self.record_given(id, out)?;
        self.expect(b";")?;
        for (at, value) in values.into_iter().enumerate() {
            let text = crate::expression::spelled("l_", &given(at));
            out.push(Statement::Assign(crate::tree::Place::whole(text, value.kind), value));
        }
        self.returns = true;
        Ok(Statement::Return(None))
    }

    /// 引数の型が、宣言の引数の型 `wanted` に合うか。`int` は `convert` なら `float` に置ける。
    pub(crate) fn argument_fits(wanted: Spec, passing: Passing, argument: &Argument, convert: bool) -> bool {
        match (wanted, argument) {
            (Spec::Plain(wanted), Argument::Plain(value)) => wanted == value.kind || (convert && passing == Passing::In && value.kind == Kind::Int && wanted == Kind::Float),
            (Spec::Record(wanted), Argument::Record(id, ..)) => wanted == *id,
            (Spec::Plain(_), Argument::Record(..)) | (Spec::Record(_), Argument::Plain(_)) => false,
        }
    }
}

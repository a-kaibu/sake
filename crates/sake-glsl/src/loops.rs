//! `for`、`while`、`do` の繰り返し。

use crate::Refused;
use crate::kind::Kind;
use crate::parse::Parser;
use crate::tree::{Expr, Node, Place, Statement};

/// 条件が合わなければ繰り返しから出る文。
fn unless(condition: Expr) -> Statement {
    let failed = Expr { node: Node::Not(Box::new(condition)), kind: Kind::Bool };
    Statement::If(failed, vec![Statement::Break], Vec::new())
}

impl Parser {
    /// 繰り返しの条件。`bool` だけ。
    fn condition(&mut self) -> Result<Expr, Refused> {
        let condition = self.expression()?;
        if condition.kind == Kind::Bool { Ok(condition) } else { Err(Refused::Invalid) }
    }

    /// 繰り返しの中身を `out` に足す。`for` と `while` の `{ }` は、条件と同じ名前の範囲。
    fn looped(&mut self, depth: u8, out: &mut Vec<Statement>) -> Result<(), Refused> {
        let depth = depth.checked_sub(1).ok_or(Refused::Syntax)?;
        self.loops = self.loops.checked_add(1).ok_or(Refused::Syntax)?;
        let read = if self.eat(b"{") { self.until_closed(depth, out) } else { self.statement(depth, out) };
        self.loops = self.loops.saturating_sub(1);
        read
    }

    /// 初めの回だけ偽の変数の名前。言語の名前の書き方と重ならない。
    fn first_round(&mut self, out: &mut Vec<Statement>) -> String {
        let name = format!("again{}", self.made);
        self.made = self.made.saturating_add(1);
        out.push(Statement::Declare(name.clone(), Kind::Bool, None));
        name
    }

    /// 二回目からだけ `after` を実行する文。`continue` もここへ戻る。
    fn from_second(name: String, after: Vec<Statement>, out: &mut Vec<Statement>) {
        out.push(Statement::If(Expr { node: Node::Name(name.clone()), kind: Kind::Bool }, after, Vec::new()));
        out.push(Statement::Assign(Place::whole(name, Kind::Bool), Expr { node: Node::Literal(b"true".to_vec()), kind: Kind::Bool }));
    }

    /// `while` の後。
    pub(crate) fn watched(&mut self, depth: u8) -> Result<Statement, Refused> {
        let start = self.locals.len();
        self.scopes.push(start);
        self.expect(b"(")?;
        let condition = self.condition()?;
        self.expect(b")")?;
        let mut body = vec![unless(condition)];
        let read = self.looped(depth, &mut body);
        self.scopes.pop();
        self.locals.truncate(start);
        read.map(|()| Statement::Loop(body))
    }

    /// `do` の後。
    pub(crate) fn repeated(&mut self, depth: u8, out: &mut Vec<Statement>) -> Result<(), Refused> {
        self.loops = self.loops.checked_add(1).ok_or(Refused::Syntax)?;
        let body = self.nested(depth);
        self.loops = self.loops.saturating_sub(1);
        let body = body?;
        if !self.eat_word(b"while") {
            return Err(Refused::Syntax);
        }
        self.expect(b"(")?;
        let condition = self.condition()?;
        self.expect(b")")?;
        self.expect(b";")?;
        let again = self.first_round(out);
        let mut rounds = Vec::new();
        Self::from_second(again, vec![unless(condition)], &mut rounds);
        rounds.push(Statement::Block(body));
        out.push(Statement::Loop(rounds));
        Ok(())
    }

    /// `for` の後。
    pub(crate) fn counted(&mut self, depth: u8, out: &mut Vec<Statement>) -> Result<(), Refused> {
        let start = self.locals.len();
        self.scopes.push(start);
        let mut inner = Vec::new();
        let read = self.clauses(depth, &mut inner);
        self.scopes.pop();
        self.locals.truncate(start);
        out.push(Statement::Block(inner));
        read
    }

    /// `for` の `(` からの全体。
    fn clauses(&mut self, depth: u8, out: &mut Vec<Statement>) -> Result<(), Refused> {
        self.expect(b"(")?;
        // 初めの文は、`;` までの宣言か代入か空。
        self.statement(depth, out)?;
        let condition = if self.eat(b";") {
            None
        } else {
            let condition = self.condition()?;
            self.expect(b";")?;
            Some(condition)
        };
        let mut after = Vec::new();
        if !self.eat(b")") {
            after.push(self.stepped()?);
            self.expect(b")")?;
        }
        let again = self.first_round(out);
        let mut rounds = Vec::new();
        Self::from_second(again, after, &mut rounds);
        rounds.extend(condition.map(unless));
        self.looped(depth, &mut rounds)?;
        out.push(Statement::Loop(rounds));
        Ok(())
    }
}

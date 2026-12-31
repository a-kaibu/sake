//! 関数の中の文と、入れ子の `{ }` の中の名前。

use crate::Refused;
use crate::expression::{DEPTH, spelled};
use crate::algebra::Operator;
use crate::kind::Kind;
use crate::parse::{Local, Parser, RESERVED};
use crate::tokens::Token;
use crate::tree::{Expr, Global, Node, Stage, Statement, Storage, Variable};

/// 代入の記号と、その前にする演算。
const ASSIGNMENTS: [(&[u8], Option<Operator>); 5] =
    [(b"=", None), (b"+=", Some(Operator::Add)), (b"-=", Some(Operator::Subtract)), (b"*=", Some(Operator::Multiply)), (b"/=", Some(Operator::Divide))];

/// 一つ足すか引く記号。
const STEPS: [(&[u8], Operator); 2] = [(b"++", Operator::Add), (b"--", Operator::Subtract)];

impl Parser {
    /// 型の名前の後の、新しく宣言する変数の名前。同じ `{ }` の中の名前は二度使えない。
    pub(crate) fn declared(&mut self, kind: Kind) -> Result<Variable, Refused> {
        let name = self.word()?;
        let reserved = RESERVED.contains(&name.as_slice()) || Kind::named(&name, self.version).is_some() || name.starts_with(b"gl_");
        let start = match self.scopes.last() {
            Some(&start) => start,
            None => 0,
        };
        if reserved || self.locals.iter().skip(start).any(|local| local.variable.name == name) {
            Err(Refused::Invalid)
        } else {
            Ok(Variable { name, kind, length: None })
        }
    }

    /// 変数を見えるようにして、HLSL での名前を返す。外の `{ }` の同じ名前とは別の名前にする。
    pub(crate) fn declare(&mut self, variable: Variable, constant: bool) -> String {
        let prefix = match self.scopes.len() {
            0 => "l_".to_owned(),
            depth => format!("l{depth}_"),
        };
        let text = spelled(&prefix, &variable.name);
        self.locals.push(Local { variable, text: text.clone(), constant, record: None });
        text
    }

    /// 宣言。型の名前の後から。
    pub(crate) fn declaration(&mut self, kind: Kind, constant: bool, out: &mut Vec<Statement>) -> Result<(), Refused> {
        loop {
            let mut variable = self.declared(kind)?;
            variable.length = self.sized()?;
            if let Some(length) = variable.length {
                self.uninitialized(constant)?;
                let text = self.declare(variable, constant);
                out.push(Statement::Array(text, kind, length));
                if !self.eat(b",") {
                    return self.expect(b";");
                }
                continue;
            }
            // 初めの値の中では、新しい名前はまだ見えない。
            let value = if self.eat(b"=") { Some(self.expression()?) } else { None };
            match &value {
                Some(value) => {
                    self.fits(value.kind, kind)?;
                    if constant && !self.is_constant(value) {
                        return Err(Refused::Invalid);
                    }
                }
                None if constant => return Err(Refused::Invalid),
                None => {}
            }
            let text = self.declare(variable, constant);
            out.push(Statement::Declare(text, kind, value));
            if !self.eat(b",") {
                return self.expect(b";");
            }
        }
    }

    /// 定数式か。
    pub(crate) fn is_constant(&self, value: &Expr) -> bool {
        match &value.node {
            Node::Literal(_) => true,
            Node::Name(text) => self.constant(text),
            Node::Build(parts) | Node::Call(_, parts) | Node::Columns(parts) | Node::Componentwise(parts) => parts.iter().all(|part| self.is_constant(part)),
            Node::Pick(one, _) | Node::Negate(one) | Node::Not(one) => self.is_constant(one),
            Node::Binary(_, left, right) => self.is_constant(left) && self.is_constant(right),
            Node::Select(condition, then, other) => self.is_constant(condition) && self.is_constant(then) && self.is_constant(other),
            Node::Invoke(..) | Node::Element(..) | Node::Sample(..) => false,
        }
    }

    /// HLSL での名前 `text` は `const` の変数か。
    pub(crate) fn constant(&self, text: &str) -> bool {
        let global = |global: &Global| global.storage == Storage::Constant && spelled("g_", &global.variable.name) == text;
        self.locals.iter().any(|local| local.constant && local.text == text) || self.shader.globals.iter().any(global)
    }

    /// 名前 `word` への代入か、一つ足すか引く文。`;` の前まで。
    pub(crate) fn assignment(&mut self, word: &[u8], before: Option<Operator>) -> Result<Statement, Refused> {
        let (target, kind) = self.target(word)?;
        let current = target.read(kind);
        let step = match before {
            Some(operator) => Some(operator),
            None => STEPS.iter().find(|(mark, _)| self.eat(mark)).map(|&(_, operator)| operator),
        };
        let value = if let Some(operator) = step {
            // 足す 1 は、左辺の成分と同じ型。
            let whole = kind == Kind::Int;
            let one = Expr { node: Node::Literal(if whole { b"1".to_vec() } else { b"1.0".to_vec() }), kind: if whole { Kind::Int } else { Kind::Float } };
            self.combined(operator, current, one)?
        } else {
            let &(_, operator) = ASSIGNMENTS.iter().find(|(mark, _)| self.eat(mark)).ok_or(Refused::Syntax)?;
            let value = self.expression()?;
            match operator {
                Some(operator) => self.combined(operator, current, value)?,
                None => value,
            }
        };
        self.fits(value.kind, kind)?;
        Ok(Statement::Assign(target, value))
    }

    /// `for` の回の後の文。
    pub(crate) fn stepped(&mut self) -> Result<Statement, Refused> {
        if let Some(&(_, operator)) = STEPS.iter().find(|(mark, _)| self.eat(mark)) {
            let word = self.word()?;
            return self.assignment(&word, Some(operator));
        }
        let word = self.word()?;
        if self.calls_function(&word) {
            let invocation = self.invocation_of(&word, DEPTH)?;
            // `for` の回の後の、構造体を返す呼び出しは読まない。
            if invocation.record.is_some() {
                return Err(Refused::Syntax);
            }
            return Ok(Statement::Invoke(invocation.called, invocation.arguments, invocation.written, invocation.gives));
        }
        self.assignment(&word, None)
    }

    /// `if` の後。
    fn conditional(&mut self, depth: u8) -> Result<Statement, Refused> {
        self.expect(b"(")?;
        let condition = self.expression()?;
        self.expect(b")")?;
        if condition.kind != Kind::Bool {
            return Err(Refused::Invalid);
        }
        let then = self.nested(depth)?;
        let other = if self.eat_word(b"else") { self.nested(depth)? } else { Vec::new() };
        Ok(Statement::If(condition, then, other))
    }

    /// 名前の範囲が一つ内側の、一つの文。
    pub(crate) fn nested(&mut self, depth: u8) -> Result<Vec<Statement>, Refused> {
        let depth = depth.checked_sub(1).ok_or(Refused::Syntax)?;
        let start = self.locals.len();
        self.scopes.push(start);
        let mut out = Vec::new();
        let read = if self.eat(b"{") { self.until_closed(depth, &mut out) } else { self.statement(depth, &mut out) };
        self.scopes.pop();
        self.locals.truncate(start);
        read.map(|()| out)
    }

    /// `}` までの文。
    pub(crate) fn until_closed(&mut self, depth: u8, out: &mut Vec<Statement>) -> Result<(), Refused> {
        while !self.eat(b"}") {
            self.statement(depth, out)?;
        }
        Ok(())
    }

    /// `return` の後。
    fn returned(&mut self, out: &mut Vec<Statement>) -> Result<Statement, Refused> {
        if let Some(id) = self.gives {
            return self.record_returned(id, out);
        }
        let value = if self.eat(b";") {
            None
        } else {
            let value = self.expression()?;
            self.expect(b";")?;
            Some(value)
        };
        match (&value, self.result) {
            (None, None) => {}
            // 1.20 でも、返す値の型は変換しない。
            (Some(value), Some(wanted)) if value.kind == wanted => {
                self.returns = true;
            }
            _ => return Err(Refused::Invalid),
        }
        Ok(Statement::Return(value))
    }

    /// 文を一つ読んで足す。
    pub(crate) fn statement(&mut self, depth: u8, out: &mut Vec<Statement>) -> Result<(), Refused> {
        if self.eat(b";") {
            return Ok(());
        }
        if matches!(self.peek(), Some(Token::Mark(mark)) if mark == b"{") {
            let inner = self.nested(depth)?;
            out.push(Statement::Block(inner));
            return Ok(());
        }
        if let Some(&(_, operator)) = STEPS.iter().find(|(mark, _)| self.eat(mark)) {
            let word = self.word()?;
            let statement = self.assignment(&word, Some(operator))?;
            out.push(statement);
            return self.expect(b";");
        }
        let word = self.word()?;
        if word == b"const" {
            if let Some(id) = self.peek().and_then(|token| if let Token::Word(word) = token { self.record_named(word) } else { None }) {
                self.at = self.at.saturating_add(1);
                return self.record_local(id, true, out);
            }
            let kind = self.kind()?;
            return self.declaration(kind, true, out);
        }
        if let Some(id) = self.record_named(&word).filter(|_| matches!(self.peek(), Some(Token::Word(_)))) {
            return self.record_local(id, false, out);
        }
        if let Some(kind) = Kind::named(&word, self.version) {
            return self.declaration(kind, false, out);
        }
        let statement = if word == b"return" {
            self.returned(out)?
        } else if word == b"if" {
            self.conditional(depth)?
        } else if word == b"for" {
            return self.counted(depth, out);
        } else if word == b"while" {
            self.watched(depth)?
        } else if word == b"do" {
            self.repeated(depth, out)?;
            return Ok(());
        } else if word == b"break" || word == b"continue" {
            if self.loops == 0 {
                return Err(Refused::Invalid);
            }
            self.expect(b";")?;
            if word == b"break" { Statement::Break } else { Statement::Continue }
        } else if word == b"discard" {
            if self.shader.stage != Stage::Fragment {
                return Err(Refused::Invalid);
            }
            self.expect(b";")?;
            Statement::Discard
        } else if self.calls_function(&word) {
            let invocation = self.invocation_of(&word, DEPTH)?;
            self.expect(b";")?;
            // 使わない構造体の答えも、置く所は要る。
            self.invoked(invocation, out);
            return Ok(());
        } else if matches!(self.peek(), Some(Token::Word(_))) {
            return Err(self.no_type(&word));
        } else if self.instance(&word).is_some() {
            self.record_statement(&word, out)?;
            return self.expect(b";");
        } else {
            let statement = self.assignment(&word, None)?;
            self.expect(b";")?;
            statement
        };
        out.push(statement);
        Ok(())
    }

    /// 関数の `{` からの中身と、値を返す `return` があるか。引数と中身の一番外は同じ範囲。
    pub(crate) fn block(&mut self) -> Result<(Vec<Statement>, bool), Refused> {
        self.expect(b"{")?;
        self.scopes.clear();
        self.returns = false;
        self.loops = 0;
        let mut body = Vec::new();
        self.until_closed(DEPTH, &mut body)?;
        Ok((crate::lower::lowered(body), self.returns))
    }
}

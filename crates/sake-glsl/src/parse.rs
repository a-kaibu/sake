//! 大域の宣言と `main` の文を読む。

use crate::Refused;
use crate::expression::DEPTH;
use crate::functions::recurses;
use crate::kind::Kind;
use crate::tokens::{Token, Version, tokens};
use crate::tree::{Expr, Global, Shader, Stage, Statement, Storage, Variable};

/// 読んでいる途中。
pub(crate) struct Parser {
    tokens: Vec<Token>,
    at: usize,
    pub(crate) shader: Shader,
    /// ソースの版。
    pub(crate) version: Version,
    /// 今の関数で宣言した引数と変数。
    pub(crate) locals: Vec<Variable>,
    /// 今の関数の、書けない引数の名前。
    pub(crate) constants: Vec<Vec<u8>>,
    /// 今の関数の呼ぶ関数の番号。
    pub(crate) calls: Vec<usize>,
    /// 今の関数の答えの型。
    pub(crate) result: Option<Kind>,
}

/// 名前にできない語。
const RESERVED: [&[u8]; 44] = [
    b"asm", b"attribute", b"bool", b"break", b"cast", b"class", b"const", b"continue", b"default", b"discard", b"do", b"double",
    b"else", b"enum", b"extern", b"external", b"false", b"fixed", b"flat", b"float", b"for", b"goto", b"half", b"if", b"in",
    b"inline", b"inout", b"input", b"int", b"interface", b"long", b"main", b"out", b"output", b"return", b"short", b"struct",
    b"switch", b"true", b"uniform", b"union", b"varying", b"void", b"while",
];

impl Parser {
    /// 次の字句。
    pub(crate) fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    /// まだ読んでいない字句。
    pub(crate) fn ahead(&self) -> &[Token] {
        self.tokens.get(self.at..).unwrap_or_default()
    }

    /// 次の字句が名前 `word` なら取る。
    pub(crate) fn eat_word(&mut self, word: &[u8]) -> bool {
        let found = matches!(self.peek(), Some(Token::Word(text)) if text == word);
        if found {
            self.at = self.at.saturating_add(1);
        }
        found
    }

    /// 次の字句を取る。
    pub(crate) fn take(&mut self) -> Result<Token, Refused> {
        let token = self.tokens.get(self.at).cloned().ok_or(Refused::Syntax)?;
        self.at = self.at.saturating_add(1);
        Ok(token)
    }

    /// 次の字句が記号 `mark` なら取る。
    pub(crate) fn eat(&mut self, mark: &[u8]) -> bool {
        let found = matches!(self.peek(), Some(Token::Mark(text)) if text == mark);
        if found {
            self.at = self.at.saturating_add(1);
        }
        found
    }

    /// 記号 `mark` を取る。
    pub(crate) fn expect(&mut self, mark: &[u8]) -> Result<(), Refused> {
        if self.eat(mark) { Ok(()) } else { Err(Refused::Syntax) }
    }

    /// 名前を取る。
    pub(crate) fn word(&mut self) -> Result<Vec<u8>, Refused> {
        match self.take()? {
            Token::Word(text) => Ok(text),
            Token::Integer(_) | Token::Float(_) | Token::Mark(_) => Err(Refused::Syntax),
        }
    }

    /// 型 `value` の値を型 `wanted` の所に置けるかを確かめる。
    fn fits(&self, value: Kind, wanted: Kind) -> Result<(), Refused> {
        let converted = value == Kind::Int && wanted == Kind::Float && self.version == Version::V120;
        if value == wanted || converted { Ok(()) } else { Err(Refused::Invalid) }
    }

    /// 型の名前と、新しく宣言する変数の名前。
    pub(crate) fn declared(&mut self, kind: Kind) -> Result<Variable, Refused> {
        let name = self.word()?;
        let reserved = RESERVED.contains(&name.as_slice()) || Kind::named(&name).is_some() || name.starts_with(b"gl_");
        if reserved || self.locals.iter().any(|local| local.name == name) {
            Err(Refused::Invalid)
        } else {
            Ok(Variable { name, kind })
        }
    }

    /// 型の名前を取る。
    pub(crate) fn kind(&mut self) -> Result<Kind, Refused> {
        Kind::named(&self.word()?).ok_or(Refused::Syntax)
    }

    /// 大域の宣言を一つ読む。
    fn global(&mut self, storage: Storage) -> Result<(), Refused> {
        let kind = self.kind()?;
        let variable = self.declared(kind)?;
        self.expect(b";")?;
        let taken = self.shader.globals.iter().any(|global| global.variable.name == variable.name);
        if taken || self.shader.functions.iter().any(|function| function.name == variable.name) {
            return Err(Refused::Invalid);
        }
        if storage == Storage::Attribute && self.shader.stage != Stage::Vertex {
            return Err(Refused::Invalid);
        }
        // 行列の属性は、言語では書けるが読まない。
        if storage == Storage::Attribute && kind.order().is_some() {
            return Err(Refused::Type);
        }
        self.shader.globals.push(Global { storage, variable });
        Ok(())
    }

    /// 関数の中の文を一つ読む。
    fn statement(&mut self) -> Result<Statement, Refused> {
        let word = self.word()?;
        if word == b"return" {
            return self.returned();
        }
        if let Some(kind) = Kind::named(&word) {
            let variable = self.declared(kind)?;
            self.expect(b"=")?;
            let value = self.expression()?;
            self.expect(b";")?;
            self.fits(value.kind, kind)?;
            self.locals.push(variable.clone());
            return Ok(Statement::Declare(variable, value));
        }
        if self.calls_function(&word) {
            let invocation = self.invocation_of(&word, DEPTH)?;
            self.expect(b";")?;
            return Ok(Statement::Invoke(invocation.called, invocation.arguments));
        }
        if self.constants.contains(&word) {
            return Err(Refused::Invalid);
        }
        let (target, kind) = self.target(&word)?;
        self.expect(b"=")?;
        let value: Expr = self.expression()?;
        self.expect(b";")?;
        self.fits(value.kind, kind)?;
        Ok(Statement::Assign(target, value))
    }

    /// `return` の後。
    fn returned(&mut self) -> Result<Statement, Refused> {
        let value = if self.eat(b";") {
            None
        } else {
            let value = self.expression()?;
            self.expect(b";")?;
            Some(value)
        };
        match (&value, self.result) {
            (None, None) => {}
            (Some(value), Some(wanted)) => self.fits(value.kind, wanted)?,
            _ => return Err(Refused::Invalid),
        }
        Ok(Statement::Return(value))
    }

    /// 関数の `{` からの中身と、値を返す `return` があるか。
    pub(crate) fn block(&mut self) -> Result<(Vec<Statement>, bool), Refused> {
        self.expect(b"{")?;
        let mut body = Vec::new();
        let mut returned = false;
        while !self.eat(b"}") {
            let statement = self.statement()?;
            returned |= matches!(statement, Statement::Return(Some(_)));
            body.push(statement);
        }
        Ok((body, returned))
    }

    /// `void main` の後。
    fn main(&mut self) -> Result<(), Refused> {
        self.expect(b"(")?;
        self.eat_word(b"void");
        self.expect(b")")?;
        self.locals.clear();
        self.constants.clear();
        self.calls.clear();
        self.result = None;
        self.shader.body = self.block()?.0;
        self.shader.calls = core::mem::take(&mut self.calls);
        Ok(())
    }

    /// 全体。`main` はただ一つ。
    fn unit(&mut self) -> Result<(), Refused> {
        let mut entered = false;
        while self.peek().is_some() {
            let word = self.word()?;
            match word.as_slice() {
                b"uniform" => self.global(Storage::Uniform)?,
                b"attribute" => self.global(Storage::Attribute)?,
                b"varying" => self.global(Storage::Varying)?,
                gives => {
                    let result = if gives == b"void" { None } else { Some(Kind::named(gives).ok_or(Refused::Syntax)?) };
                    let name = self.word()?;
                    if name != b"main" {
                        self.function(result, name)?;
                    } else if entered || result.is_some() {
                        return Err(Refused::Invalid);
                    } else {
                        self.main()?;
                        entered = true;
                    }
                }
            }
        }
        if recurses(&self.shader.functions) {
            Err(Refused::Invalid)
        } else if entered {
            Ok(())
        } else {
            Err(Refused::Syntax)
        }
    }
}

/// 段 `stage` のソースを読む。
///
/// # Errors
///
/// 読める書き方の外なら [`Refused`]。
pub fn read(stage: Stage, source: &[u8]) -> Result<Shader, Refused> {
    let shader = Shader { stage, globals: Vec::new(), functions: Vec::new(), body: Vec::new(), calls: Vec::new(), transformed: false, colored: false };
    let (version, tokens) = tokens(source)?;
    let mut parser = Parser { tokens, at: 0, shader, version, locals: Vec::new(), constants: Vec::new(), calls: Vec::new(), result: None };
    parser.unit()?;
    Ok(parser.shader)
}

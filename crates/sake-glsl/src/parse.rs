//! 大域の宣言と `main` の文を読む。

use crate::Refused;
use crate::functions::recurses;
use crate::kind::Kind;
use crate::tokens::{Token, Version, tokens};
use crate::tree::{Global, Shader, Stage, Storage, Variable};

/// 読んでいる途中。
pub(crate) struct Parser {
    pub(crate) tokens: Vec<Token>,
    pub(crate) at: usize,
    pub(crate) shader: Shader,
    /// ソースの版。
    pub(crate) version: Version,
    /// 今の関数で見えている引数と変数。
    pub(crate) locals: Vec<Local>,
    /// 入れ子の `{ }` ごとの、`locals` の始まり。
    pub(crate) scopes: Vec<usize>,
    /// 今の関数の呼ぶ関数の番号。
    pub(crate) calls: Vec<usize>,
    /// 今の関数の答えの型。
    pub(crate) result: Option<Kind>,
    /// 今の関数に、値を返す `return` がある。
    pub(crate) returns: bool,
    /// 今の文を囲む繰り返しの数。
    pub(crate) loops: u8,
    /// 繰り返しの足した変数の数。
    pub(crate) made: usize,
}

/// 引数か変数。
pub(crate) struct Local {
    pub(crate) variable: Variable,
    /// HLSL での名前。
    pub(crate) text: String,
    /// `const`
    pub(crate) constant: bool,
}

/// 名前にできない語。
pub(crate) const RESERVED: [&[u8]; 44] = [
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
    pub(crate) fn fits(&self, value: Kind, wanted: Kind) -> Result<(), Refused> {
        let converted = value == Kind::Int && wanted == Kind::Float && self.version == Version::V120;
        if value == wanted || converted { Ok(()) } else { Err(Refused::Invalid) }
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
        // `int` と `bool` は段の間を渡せない。一様変数の呼び出しは読まない。
        if matches!(kind, Kind::Int | Kind::Bool) {
            return Err(if storage == Storage::Uniform { Refused::Type } else { Refused::Invalid });
        }
        let taken = self.shader.globals.iter().any(|global| global.variable.name == variable.name);
        if taken {
            return Err(Refused::Invalid);
        }
        if self.shader.functions.iter().any(|function| function.name == variable.name) {
            return Err(Refused::Name);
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

    /// `void main` の後。
    fn main(&mut self) -> Result<(), Refused> {
        self.expect(b"(")?;
        self.eat_word(b"void");
        self.expect(b")")?;
        self.locals.clear();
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
    let mut parser = Parser { tokens, at: 0, shader, version, locals: Vec::new(), scopes: Vec::new(), calls: Vec::new(), result: None, returns: false, loops: 0, made: 0 };
    parser.unit()?;
    Ok(parser.shader)
}

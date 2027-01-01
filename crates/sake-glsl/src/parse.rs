//! 大域の宣言と `main` の文を読む。

use crate::Refused;
use crate::fixed;
use crate::functions::recurses;
use crate::kind::Kind;
use crate::records::{Record, Shape};
use crate::tokens::{Token, Version, tokens};
use crate::tree::{Shader, Stage, Statement, Storage, Variable};

/// 読んでいる途中。
pub(crate) struct Parser {
    pub(crate) tokens: Vec<Token>,
    pub(crate) at: usize,
    pub(crate) shader: Shader,
    /// ソースの版。
    pub(crate) version: Version,
    /// 画素の段でも `texture2DLod` などを読める。
    pub(crate) lod: bool,
    /// 今の関数で見えている引数と変数。
    pub(crate) locals: Vec<Local>,
    /// 入れ子の `{ }` ごとの、`locals` の始まり。
    pub(crate) scopes: Vec<usize>,
    /// 今の関数の呼ぶ関数の番号。
    pub(crate) calls: Vec<usize>,
    /// 今の関数の答えの型。
    pub(crate) result: Option<Kind>,
    /// 今の関数の構造体の答えの型。
    pub(crate) gives: Option<usize>,
    /// 今の関数に、値を返す `return` がある。
    pub(crate) returns: bool,
    /// 今の文を囲む繰り返しの数。
    pub(crate) loops: u8,
    /// 文と繰り返しの足した変数の数。
    pub(crate) made: usize,
    /// 構造体の型。
    pub(crate) records: Vec<Record>,
    /// 大域の構造体の変数の名前と型。
    pub(crate) instances: Vec<(Vec<u8>, Shape)>,
    /// `main` の初めにする、一様変数の配列の写し。
    pub(crate) prologue: Vec<Statement>,
}

/// 引数か変数。
pub(crate) struct Local {
    pub(crate) variable: Variable,
    /// HLSL での名前。
    pub(crate) text: String,
    /// `const`
    pub(crate) constant: bool,
    /// 構造体の変数なら型。欄は別の名前を持つ。
    pub(crate) record: Option<usize>,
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
        { let word = self.word()?; Kind::named(&word, self.version) }.ok_or(Refused::Syntax)
    }

    /// `void main` の後。
    fn main(&mut self) -> Result<(), Refused> {
        self.expect(b"(")?;
        self.eat_word(b"void");
        self.expect(b")")?;
        self.locals.clear();
        self.calls.clear();
        self.result = None;
        self.gives = None;
        let mut body = core::mem::take(&mut self.prologue);
        body.extend(self.block()?.0);
        self.shader.body = body;
        self.shader.calls = core::mem::take(&mut self.calls);
        Ok(())
    }

    /// `vec4 gl_TexCoord[N]` の宣言し直しなら、`;` の前まで取る。
    fn redeclares(&mut self) -> bool {
        let word = |ahead: usize, wanted: &[u8]| matches!(self.tokens.get(self.at.saturating_add(ahead)), Some(Token::Word(text)) if text == wanted);
        let found = word(0, b"vec4") && word(1, b"gl_TexCoord");
        if found {
            // 語と名前と `[N]`。
            self.at = self.at.saturating_add(5);
        }
        found
    }

    /// 全体。`main` はただ一つ。
    fn unit(&mut self) -> Result<(), Refused> {
        let mut entered = false;
        while self.peek().is_some() {
            let word = self.word()?;
            match word.as_slice() {
                b"uniform" => self.global(Storage::Uniform)?,
                b"attribute" => self.global(Storage::Attribute)?,
                // `gl_TexCoord` の大きさを決める宣言し直し。数は先に読んである。
                b"varying" if self.redeclares() => self.expect(b";")?,
                b"varying" => self.global(Storage::Varying)?,
                b"const" => self.global(Storage::Constant)?,
                b"struct" => self.record_global(Storage::Private, b"struct")?,
                named if self.record_named(named).is_some() && !matches!(self.tokens.get(self.at.saturating_add(1)), Some(Token::Mark(mark)) if mark == b"(") => self.record_global(Storage::Private, named)?,
                gives => {
                    let record = self.record_named(gives);
                    let result = if gives == b"void" || record.is_some() { None } else { Some(Kind::named(gives, self.version).ok_or_else(|| self.no_type(gives))?) };
                    // 名前の後が `(` なら関数、他は修飾子の無い変数。
                    let function = matches!(self.tokens.get(self.at.saturating_add(1)), Some(Token::Mark(mark)) if mark == b"(");
                    if result.is_some() && !function {
                        self.at = self.at.saturating_sub(1);
                        self.global(Storage::Private)?;
                        continue;
                    }
                    let name = self.word()?;
                    if name != b"main" {
                        self.function(result, record, name)?;
                    } else if entered || result.is_some() || record.is_some() {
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
    let shader = Shader { stage, globals: Vec::new(), functions: Vec::new(), body: Vec::new(), calls: Vec::new(), matrices: [false; 4], textured: false, coords: 0, fronted: false, backed: false, multi: [false; 8], located: false, sided: false, sloped: false, implicit: Vec::new(), outputs: [false; 2], colored: false, normal: false, positioned: false, reads: Vec::new() };
    let (header, tokens) = tokens(source)?;
    let (version, lod) = (header.version, header.lod);
    // 一方に書くシェーダーは、他方に書けない。
    let writes = |name: &[u8]| tokens.iter().any(|token| matches!(token, Token::Word(word) if word == name));
    if writes(b"gl_FragColor") && writes(b"gl_FragData") {
        return Err(Refused::Invalid);
    }
    let shader = Shader { coords: fixed::coords(&tokens)?, ..shader };
    let mut parser = Parser { tokens, at: 0, shader, version, lod, locals: Vec::new(), scopes: Vec::new(), calls: Vec::new(), result: None, gives: None, returns: false, loops: 0, made: 0, records: Vec::new(), instances: Vec::new(), prologue: Vec::new() };
    parser.unit()?;
    crate::flow::assigned(&parser.shader)?;
    Ok(parser.shader)
}

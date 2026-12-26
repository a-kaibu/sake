//! 式を読む。

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::{Kind as Lexeme, Token};
use crate::kinds::{Kind, Scalar, Shape, Type};
use crate::reader::{Halt, span};
use crate::scope::Symbol;
use crate::tree::{Binary, Expr, Node, Unary, Value};
use crate::{Compiler, Maybe, words};

/// 演算と、その強さ。
const OPERATORS: [(&[u8], Binary, u8); 18] = [
    (b"||", Binary::Either, 1),
    (b"&&", Binary::Both, 2),
    (b"|", Binary::Or, 3),
    (b"^", Binary::Exclusive, 4),
    (b"&", Binary::And, 5),
    (b"==", Binary::Same, 6),
    (b"!=", Binary::Differ, 6),
    (b"<", Binary::Less, 7),
    (b">", Binary::More, 7),
    (b"<=", Binary::AtMost, 7),
    (b">=", Binary::AtLeast, 7),
    (b"<<", Binary::Left, 8),
    (b">>", Binary::Right, 8),
    (b"+", Binary::Add, SUM),
    (b"-", Binary::Subtract, SUM),
    (b"*", Binary::Multiply, 10),
    (b"/", Binary::Divide, 10),
    (b"%", Binary::Modulo, 10),
];

/// 和の強さ。`<` `>` で囲む型の引数は、これより弱い演算を含まない。
pub(super) const SUM: u8 = 9;

/// 演算して代入する記号。
const MODIFIERS: [(&[u8], Binary); 10] = [
    (b"+=", Binary::Add),
    (b"-=", Binary::Subtract),
    (b"*=", Binary::Multiply),
    (b"/=", Binary::Divide),
    (b"%=", Binary::Modulo),
    (b"&=", Binary::And),
    (b"|=", Binary::Or),
    (b"^=", Binary::Exclusive),
    (b"<<=", Binary::Left),
    (b">>=", Binary::Right),
];

/// 文の頭の名前の後ろに来てよい記号。
const FOLLOWING: [&[u8]; 38] = [
    b";", b",", b".", b"?", b")", b"[", b"(", b"+", b"-", b"*", b"/", b"%", b"^", b"&", b"|", b"&&", b"||", b"<", b">", b"<=", b">=",
    b"==", b"!=", b"<<", b">>", b"=", b"+=", b"-=", b"*=", b"/=", b"%=", b"&=", b"|=", b"^=", b"<<=", b">>=", b"++", b"--",
];

/// 式の始まる場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Start {
    /// 文の頭か `(` の後ろ。型の名前も来うる。
    Loose,
    /// 式だけが来る。
    Tight,
}

impl Compiler {
    /// 読点でつながる式。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 読点でつながる式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Start) -> Result<Maybe, Halt>)]
    pub(super) fn expression(&mut self, start: Start) -> Result<Maybe, Halt> {
        let mut left = self.assignment(start)?;
        while self.read.eat(b",")? {
            let right = self.assignment(Start::Tight)?;
            left = self.comma(left, right);
        }
        Ok(left)
    }

    /// 代入の式。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 代入の式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Start) -> Result<Maybe, Halt>)]
    pub(super) fn assignment(&mut self, start: Start) -> Result<Maybe, Halt> {
        let left = self.conditional(start)?;
        if self.read.eat(b"=")? {
            let right = self.assignment(Start::Tight)?;
            return Ok(self.assign(left, right));
        }
        for (mark, operator) in MODIFIERS {
            if self.read.eat(mark)? {
                let right = self.assignment(Start::Tight)?;
                return Ok(self.modify(operator, left, right));
            }
        }
        Ok(left)
    }

    /// `? :` の式。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 条件と二つの値の型を合わせた式。`?` が続かなければ中の式のまま @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Start) -> Result<Maybe, Halt>)]
    pub(super) fn conditional(&mut self, start: Start) -> Result<Maybe, Halt> {
        let choice = self.binary(start, 1)?;
        if !self.read.eat(b"?")? {
            return Ok(choice);
        }
        let left = self.expression(Start::Tight)?;
        self.expect(b":")?;
        let right = self.assignment(Start::Tight)?;
        Ok(self.choose(choice, left, right))
    }

    /// 強さ `floor` 以上の演算でつながる式。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 強さ `floor` 以上の演算でつながる式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Start, u8) -> Result<Maybe, Halt>)]
    pub(super) fn binary(&mut self, start: Start, floor: u8) -> Result<Maybe, Halt> {
        let mut left = self.unary(start)?;
        loop {
            let mut found = None;
            for (mark, operator, strength) in OPERATORS {
                if strength >= floor && self.read.at(mark)? {
                    found = Some((operator, strength));
                }
            }
            let Some((operator, strength)) = found else { return Ok(left) };
            self.read.read_on()?;
            let right = self.binary(Start::Tight, strength.saturating_add(1))?;
            left = self.operate(operator, left, right);
        }
    }

    /// 頭に演算の付く式。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 頭に演算の付く式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Start) -> Result<Maybe, Halt>)]
    pub(super) fn unary(&mut self, start: Start) -> Result<Maybe, Halt> {
        let token = self.read.glance(0)?;
        for (mark, operator) in [(&b"+"[..], Unary::Plus), (b"-", Unary::Minus), (b"!", Unary::Not), (b"~", Unary::Invert)] {
            if self.read.eat(mark)? {
                let inner = self.unary(Start::Tight)?;
                let place = span(token.place, self.read.last);
                return Ok(self.single(operator, inner, place));
            }
        }
        for (mark, grow) in [(&b"++"[..], true), (b"--", false)] {
            if self.read.eat(mark)? {
                let inner = self.unary(Start::Tight)?;
                let place = span(token.place, self.read.last);
                return Ok(self.step(grow, false, inner, place));
            }
        }
        if self.read.at(b"(")? && self.type_ahead(1)?
            && let Some(cast) = self.cast()? {
                return Ok(cast);
            }
        let first = self.primary(start)?;
        self.postfix(first)
    }

    /// `(` 型 `)` 式。型の後ろが `(` なら、値を作る式なので `None`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `(` 型 `)` 式。型の後ろが `(` なら、値を作る式なので `None` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<Maybe>, Halt>)]
    fn cast(&mut self) -> Result<Option<Maybe>, Halt> {
        if self.maker_ahead(1)? {
            return Ok(None);
        }
        let open = self.read.read_on()?;
        let wanted = self.guarded(|own| {
            let (_, kind) = own.specifier(super::usage::Spot::Bare)?;
            own.dimensions(kind)
        })?;
        let inner = self.unary(Start::Tight)?;
        let place = span(open.place, self.read.last);
        let (Some(wanted), Some(inner)) = (wanted, inner) else { return Ok(Some(None)) };
        Ok(Some(self.convert_to(inner, &wanted.kind, place)))
    }

    /// `(` の後ろを `body` で読み、`)` で閉じる。誤りがあれば `)` まで飛ばす。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `(` の後ろを `body` で読み、`)` で閉じる。誤りがあれば `)` まで飛ばす @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, _) -> Result<Option<T>, Halt>)]
    pub(super) fn guarded<T>(&mut self, body: impl FnOnce(&mut Self) -> Result<T, Halt>) -> Result<Option<T>, Halt> {
        let result = body(self).and_then(|value| self.expect(b")").map(|_| value));
        match result {
            Ok(value) => Ok(Some(value)),
            Err(Halt::Syntax) => {
                self.read.skip(b")")?;
                Ok(None)
            }
            Err(halt) => Err(halt),
        }
    }

    /// 引数の並び。`(` を取った後から読む。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 引数の並び。`(` を取った後から読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<Vec<Maybe>>, Halt>)]
    pub(super) fn arguments(&mut self) -> Result<Option<Vec<Maybe>>, Halt> {
        self.guarded(|own| {
            let mut all = Vec::new();
            if own.read.at(b")")? {
                return Ok(all);
            }
            loop {
                all.push(own.assignment(Start::Tight)?);
                if !own.read.eat(b",")? {
                    return Ok(all);
                }
            }
        })
    }

    /// 後ろに付くもの: `.名前` `[ ]` `++` `--`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 後ろに付くもの: `.名前` `[ ]` `++` `--` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Maybe) -> Result<Maybe, Halt>)]
    fn postfix(&mut self, first: Maybe) -> Result<Maybe, Halt> {
        let mut own = first;
        let from = own.as_ref().map(|expr| expr.place).absent(Absent::Omitted, self.read.last);
        loop {
            if self.read.eat(b".")? {
                let token = self.declarator()?;
                let name = self.read.text(&token).to_vec();
                if self.read.eat(b"(")? {
                    let arguments = self.arguments()?.absent_default(Absent::Omitted);
                    own = self.unseen(|this| this.method(own, &name, arguments, span(from, this.read.last)));
                } else {
                    own = self.subscript(own, &name, span(from, token.place));
                }
            } else if self.read.eat(b"[")? {
                let index = self.expression(Start::Tight)?;
                self.expect(b"]")?;
                own = self.unseen(|this| this.index(own, index, span(from, this.read.last)));
            } else if self.read.at(b"++")? || self.read.at(b"--")? {
                let grow = self.read.at(b"++")?;
                self.read.read_on()?;
                own = self.step(grow, true, own, span(from, self.read.last));
            } else if self.read.at(b"`")? {
                self.read.read_on()?;
                return Err(self.unexpected());
            } else {
                return Ok(own);
            }
        }
    }

    /// 式の一番内側。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 式の一番内側 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Start) -> Result<Maybe, Halt>)]
    fn primary(&mut self, start: Start) -> Result<Maybe, Halt> {
        let token = self.read.glance(0)?;
        match token.kind {
            Lexeme::Integer | Lexeme::Float => {
                self.read.read_on()?;
                Ok(self.numeral(&token))
            }
            Lexeme::String => {
                while self.read.glance(0)?.kind == Lexeme::String {
                    self.read.read_on()?;
                }
                let place = span(token.place, self.read.last);
                Ok(Some(Expr { node: Node::Text, kind: Type::from(Kind::Text).constant(), place }))
            }
            Lexeme::Word => self.identifier(&token, start),
            Lexeme::Mark if self.read.at(b"(")? => {
                self.read.read_on()?;
                let inner = self.guarded(|own| own.expression(Start::Loose))?.flatten();
                let place = span(token.place, self.read.last);
                Ok(inner.map(|expr| Expr { place, ..expr }))
            }
            Lexeme::Mark | Lexeme::Quote | Lexeme::Newline | Lexeme::End => Err(self.unexpected()),
        }
    }

    /// 語で始まる式。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 型の名前・組み込み関数・変数・真偽の値のどれかの式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Token, Start) -> Result<Maybe, Halt>)]
    fn identifier(&mut self, token: &Token, start: Start) -> Result<Maybe, Halt> {
        let name = self.read.text(token).to_vec();
        let place = token.place;
        let known = match name.as_slice() {
            b"true" | b"false" => Some((Node::Literal(Value::Bool(name == b"true")), Type::number(Scalar::Bool, Shape::One))),
            b"NULL" => Some((Node::Null, Type::from(Kind::Null).constant())),
            _ => None,
        };
        if let Some((node, kind)) = known {
            self.read.read_on()?;
            return Ok(Some(Expr { node, kind, place }));
        }
        if self.object_literal(&name)? {
            return Ok(None);
        }
        if self.type_ahead(0)? && !words::heads(&name) {
            let (kind, _) = self.type_name()?;
            self.expect(b"(")?;
            let Some(arguments) = self.arguments()? else { return Ok(None) };
            return Ok(self.unseen(|this| this.construct(&kind, arguments, span(place, this.read.last))));
        }
        if words::reserved(&name) {
            return Err(self.unexpected());
        }
        if start == Start::Loose {
            self.recognize(token)?;
        }
        self.read.read_on()?;
        if self.read.eat(b"(")? {
            let arguments = self.arguments()?.absent_default(Absent::Omitted);
            return Ok(self.unseen(|this| this.call(&name, arguments, span(place, this.read.last))));
        }
        Ok(self.variable(&name, place))
    }

    /// 文の頭の名前を、後ろの字句で確かめる。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 文の頭の名前を、後ろの字句で確かめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Token) -> Result<(), Halt>)]
    fn recognize(&mut self, token: &Token) -> Result<(), Halt> {
        let next = self.read.glance(1)?;
        let text = self.read.text(&next).to_vec();
        if next.kind == Lexeme::Mark && FOLLOWING.iter().chain(&[&b"`"[..]]).any(|mark| **mark == *text) {
            return Ok(());
        }
        self.unrecognized(token);
        let plain = next.kind == Lexeme::Word && !words::reserved(&text) && !self.type_word(&text) && crate::usage::Word::of(&text).is_none();
        if plain {
            self.unrecognized(&next);
        }
        Err(Halt::End)
    }

    /// 知らない名前だと書く。
    ///
    /// # 契約
    /// - 後: 知らない名前だと書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Token) -> ())]
    pub(super) fn unrecognized(&mut self, token: &Token) {
        let name = self.read.text(token).to_vec();
        self.wrong(token.place, "X3000", &[b"unrecognized identifier '", &name, b"'"]);
    }

    /// 変数の値。
    ///
    /// # 契約
    /// - 後: 変数か、`cbuffer` の要素か、`this` の要素の式。知らない名前なら誤りを書いて無い @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8], crate::Place) -> Maybe)]
    fn variable(&mut self, name: &[u8], place: crate::Place) -> Maybe {
        let found = self.lookup(name).cloned().absent(Absent::NotFound, Symbol::Other);
        match found {
            Symbol::Variable(number) => {
                let kind = self.program.variables.get(number).map(|variable| variable.kind.clone())?;
                Some(Expr { node: Node::Variable(number), kind, place })
            }
            Symbol::Function(_) => {
                self.wrong(place, "X3005", &[b"'", name, b"': identifier represents a function, not a variable"]);
                None
            }
            Symbol::Member => {
                let this = self.this(place);
                if this.is_none() {
                    self.instance(place);
                }
                self.subscript(this, name, place)
            }
            Symbol::Type(_) | Symbol::Other => {
                if !self.stating {
                    self.undeclared(name, place);
                }
                None
            }
        }
    }

    /// 変数でない名前 `name` の誤りを書く。
    ///
    /// # 契約
    /// - 後: 型の欄を `::` で指していれば X3018、他は X3004 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8], crate::Place) -> ())]
    fn undeclared(&mut self, name: &[u8], place: crate::Place) {
        if let Some((class, last)) = self.split(name)
            && class.members().iter().any(|member| member.name == last)
        {
            self.wrong(place, "X3018", &[b"invalid subscript '", name, b"'"]);
            return;
        }
        self.wrong(place, "X3004", &[b"undeclared identifier '", name, b"'"]);
    }

    /// 名前の指すもの。名前空間の中なら、その名前も探す。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 名前の指すもの。名前空間の中なら、その名前も探す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Option<&Symbol>)]
    pub(super) fn lookup(&self, name: &[u8]) -> Option<&Symbol> {
        if let Some(own) = name.strip_prefix(b"::") {
            return self.scopes.global(own);
        }
        if !self.prefix.is_empty()
            && let Some(found) = self.scopes.find(&[self.prefix.as_slice(), name].concat())
        {
            return Some(found);
        }
        self.scopes.find(name)
    }

    /// 書かれた数。大きすぎれば値にならない。
    ///
    /// # 契約
    /// - 後: 書かれた数。大きすぎれば値にならない @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Token) -> Maybe)]
    fn numeral(&mut self, token: &Token) -> Maybe {
        let bytes = self.read.text(token);
        let (value, scalar, loose) = if token.kind == Lexeme::Float {
            let (value, suffix) = sake_shader::preprocess::parse(bytes);
            let scalar = match suffix {
                Some('h' | 'H') => Scalar::Half,
                Some('l' | 'L') => Scalar::Double,
                Some(_) | None => Scalar::Float,
            };
            if scalar == Scalar::Double && self.profile.get(3..4) == Some("4") {
                let text = format!("{} does not support doubles", self.profile);
                self.later(token.place, "X3651", text);
            }
            (Value::Real(value), scalar, suffix.is_none())
        } else {
            let Some((value, unsigned)) = sake_shader::preprocess::whole(bytes) else {
                self.broken = true;
                return None;
            };
            if unsigned { (Value::Uint(value), Scalar::Uint, false) } else { (Value::Int(value.cast_signed()), Scalar::Int, i32::try_from(value).is_ok()) }
        };
        let node = if loose { Node::Loose(value) } else { Node::Literal(value) };
        Some(Expr { node, kind: Type::number(scalar, Shape::One), place: token.place })
    }
}

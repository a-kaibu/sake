//! 式の最小の形: 名前と数。
use super::*;

impl Compiler {
    /// 式の一番内側。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 式の一番内側 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Start) -> Result<Maybe, Halt>)]
    pub(super) fn primary(&mut self, start: Start) -> Result<Maybe, Halt> {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Token, Start) -> Result<Maybe, Halt>)]
    pub(super) fn identifier(&mut self, token: &Token, start: Start) -> Result<Maybe, Halt> {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Token) -> Result<(), Halt>)]
    pub(super) fn recognize(&mut self, token: &Token) -> Result<(), Halt> {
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
    #[flux_rs::spec(fn(&mut Self, &Token) -> ())]
    pub(crate) fn unrecognized(&mut self, token: &Token) {
        let name = self.read.text(token).to_vec();
        self.wrong(token.place, "X3000", &[b"unrecognized identifier '", &name, b"'"]);
    }

    /// 変数の値。
    ///
    /// # 契約
    /// - 後: 変数か、`cbuffer` の要素か、`this` の要素の式。知らない名前なら誤りを書いて無い @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u8], crate::Place) -> Maybe)]
    pub(super) fn variable(&mut self, name: &[u8], place: crate::Place) -> Maybe {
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
    #[flux_rs::spec(fn(&mut Self, &[u8], crate::Place) -> ())]
    pub(super) fn undeclared(&mut self, name: &[u8], place: crate::Place) {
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
    #[flux_rs::spec(fn(&Self, &[u8]) -> Option<&Symbol>)]
    pub(crate) fn lookup(&self, name: &[u8]) -> Option<&Symbol> {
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
    #[flux_rs::spec(fn(&mut Self, &Token) -> Maybe)]
    pub(super) fn numeral(&mut self, token: &Token) -> Maybe {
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

//! 構造体の宣言。

use std::rc::Rc;

use sake_shader::preprocess::{Kind as Lexeme, Token};
use crate::declare::Head;
use crate::kinds::{Body, Kind, Member, Struct, Type};
use crate::method::Later;
use crate::reader::{Halt, span};
use crate::scope::Symbol;
use crate::tree::{Home, Initial, Variable};
use crate::usage::{Spot, Usage, Word};
use crate::{Compiler, words};

impl Compiler {
    /// `struct` か `class` か `interface`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `struct` か `class` か `interface` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    // Flux の内部エラーでこの関数の中身は読めないので、署名だけを与える。
    #[flux_rs::trusted]
    #[flux_rs::spec(fn(&mut Self) -> Result<Type, Halt>)]
    pub(super) fn structure(&mut self) -> Result<Type, Halt> {
        let token = self.read.read_on()?;
        let word = match self.read.text(&token) {
            b"class" => "class",
            b"interface" => "interface",
            _ => "struct",
        };
        let mut name = Vec::new();
        let mut named = token.place;
        if !self.read.at(b"{")? {
            let token = self.declarator()?;
            name = self.read.text(&token).to_vec();
            named = token.place;
            let defines = self.read.at(b"{")? || self.read.at(b":")?;
            if !defines && !self.read.at(b";")? && let Some(Symbol::Type(kind)) = self.lookup(&name) {
                return Ok(kind.clone());
            }
            self.fresh(&name, token.place);
            if !defines {
                return Err(self.unexpected());
            }
        }
        let bases = self.bases(word)?;
        self.expect(b"{")?;
        let number = self.structs;
        self.structs = number.saturating_add(1);
        let own = Rc::new(Struct { name: name.clone(), bases: bases.clone(), number, body: Body::default(), word });
        self.titled(&own);
        let (variables, functions) = (self.program.variables.len(), self.program.functions.len());
        let (body, later) = self.members(&own)?;
        let own = Rc::new(Struct { name, bases, number, body, word });
        let kind = self.titled(&own);
        for variable in self.program.variables.iter_mut().skip(variables) {
            variable.kind.complete(&own);
        }
        for function in self.program.functions.iter_mut().skip(functions) {
            function.result.complete(&own);
            if let Some(owner) = &mut function.owner
                && *owner == own
            {
                *owner = Rc::clone(&own);
            }
        }
        self.implemented(&own, named);
        self.settle()?;
        self.bodies(later)?;
        Ok(kind)
    }

    /// 構造体 `own` の型を、その名前で使えるようにする。
    ///
    /// # 契約
    /// - 後: 名前があれば、今の範囲でその名前が型を指す。答えは `own` の型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Rc<Struct>) -> Type)]
    fn titled(&mut self, own: &Rc<Struct>) -> Type {
        let kind = Type::from(Kind::Struct(Rc::clone(own)));
        if !own.name.is_empty() {
            let full = self.qualified(&own.name);
            self.scopes.put(full, Symbol::Type(kind.clone()));
        }
        kind
    }

    /// `: 継ぐ構造体, …`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 継ぐ構造体の並び。構造体でない名前は誤りを書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &str) -> Result<Vec<Rc<Struct>>, Halt>)]
    fn bases(&mut self, word: &str) -> Result<Vec<Rc<Struct>>, Halt> {
        let mut bases: Vec<Rc<Struct>> = Vec::new();
        if !self.read.eat(b":")? {
            return Ok(bases);
        }
        let start = self.read.glance(0)?.place;
        loop {
            let token = self.read.glance(0)?;
            let name = self.read.text(&token).to_vec();
            let found = match self.lookup(&name) {
                Some(Symbol::Type(kind)) => kind.as_struct().map(Rc::clone),
                Some(Symbol::Variable(_) | Symbol::Function(_) | Symbol::Member | Symbol::Other) | None => None,
            };
            let Some(base) = found.filter(|_| token.kind == Lexeme::Word) else { return Err(self.unexpected()) };
            self.read.read_on()?;
            if word == "interface" {
                self.wrong(token.place, "X3107", &[b"interfaces cannot inherit from other types"]);
            }
            if base.word != "interface" && bases.iter().any(|own| own.word != "interface") {
                self.wrong(span(start, token.place), "X3095", &[b"multiple concrete base types specified"]);
            }
            bases.push(base);
            if !self.read.eat(b",")? {
                return Ok(bases);
            }
        }
    }

    /// 要素の並び。`}` まで。答えには、後から読む関数の中身も付ける。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 要素の並び。`}` まで。答えには、後から読む関数の中身も付ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Rc<Struct>) -> Result<(Body, Vec<Later>), Halt>)]
    fn members(&mut self, owner: &Rc<Struct>) -> Result<(Body, Vec<Later>), Halt> {
        let members: Vec<Member> = owner.bases.iter().flat_map(|base| base.members().iter().cloned()).collect();
        let inherited = members.len();
        let mut body = Body { members, ..Body::default() };
        let mut later = Vec::new();
        while !self.read.eat(b"}")? {
            let attributes = self.attributes()?;
            let token = self.read.glance(0)?;
            if !self.type_ahead(0)? && Word::of(self.read.text(&token)).is_none_or(|word| !word.allowed(Spot::Member)) {
                let text = self.read.text(&token).to_vec();
                if token.kind == Lexeme::Word && !words::reserved(&text) {
                    self.unrecognized(&token);
                    return Err(Halt::End);
                }
                return Err(self.unexpected());
            }
            let (usage, kind) = self.specifier(Spot::Member)?;
            let token = self.declarator()?;
            if self.read.at(b"(")? {
                let name = self.read.text(&token).to_vec();
                if body.members.iter().skip(inherited).any(|member| member.name == name) {
                    self.wrong(token.place, "X3003", &[b"'", &owner.titled(&name), b"' already defined as a variable"]);
                }
                let known = body.named(&name);
                let (number, own) = self.declared(owner, &Head { usage, kind }, token, attributes, &known)?;
                if !known.contains(&number) {
                    body.functions.push((name, number));
                }
                later.extend(own);
                continue;
            }
            self.listed_members(owner, (usage, &kind), token, inherited, &mut body)?;
            self.expect(b";")?;
            self.settle()?;
        }
        Ok((body, later))
    }

    /// `,` で並んだ要素か `static` の変数。`token` が一つ目の名前。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `;` の手前まで、書かれた順に [`Compiler::member`] で足す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self, body
    /// - 失敗: 変えうる self, body — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Rc<Struct>, (Usage, &Type), Token, usize, &mut Body) -> Result<(), Halt>)]
    fn listed_members(&mut self, owner: &Rc<Struct>, head: (Usage, &Type), mut token: Token, inherited: usize, body: &mut Body) -> Result<(), Halt> {
        loop {
            self.member(owner, head, token, inherited, body)?;
            if !self.read.eat(b",")? {
                return Ok(());
            }
            token = self.declarator()?;
        }
    }

    /// 要素か `static` の変数1つ。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 要素か `static` の変数1つ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self, body
    /// - 失敗: 変えうる self, body — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Rc<Struct>, (Usage, &Type), Token, usize, &mut Body) -> Result<(), Halt>)]
    fn member(&mut self, owner: &Rc<Struct>, head: (Usage, &Type), token: Token, inherited: usize, body: &mut Body) -> Result<(), Halt> {
        let (usage, kind) = head;
        let name = self.read.text(&token).to_vec();
        let full = owner.titled(&name);
        if kind.innermost().as_struct().is_some_and(|own| own == owner) {
            self.wrong(token.place, "X3111", &[b"'", &name, b"': types cannot contain members of their own type"]);
            return Err(Halt::End);
        }
        let made = self.dimensions(kind.clone())?.kind;
        let shaped = span(token.place, self.read.last);
        let marks = self.marks()?;
        let mut initial = None;
        if self.read.eat(b"=")? {
            initial = self.assignment(super::expression::Start::Tight)?;
            if !usage.has(Word::Static) {
                let text = b"': struct/class members cannot have default values";
                self.wrong(span(token.place, self.read.last), "X3009", &[b"'", &full, text]);
            }
        }
        for (word, code, text) in [(Word::Uniform, "X3047", "uniform"), (Word::Const, "X3035", "const"), (Word::Extern, "X3006", "extern")] {
            if usage.has(word) && !usage.has(Word::Static) {
                let text = format!("': struct/class members cannot be declared '{text}'");
                self.wrong(token.place, code, &[b"'", &name, text.as_bytes()]);
            }
        }
        if owner.word == "interface" {
            self.wrong(token.place, "X3104", &[b"'", &name, b"': interfaces cannot contain data"]);
        }
        if made.as_array().is_some_and(|(_, count)| count == 0) {
            self.wrong(shaped, "X3072", &[b"'", &full, b"': array dimensions of struct/class members must be explicit"]);
        }
        let taken = body.members.iter().skip(inherited).any(|member| member.name == name)
            || body.functions.iter().any(|own| own.0 == name)
            || body.statics.iter().any(|own| own.0 == name);
        if taken {
            self.wrong(token.place, "X3003", &[b"redefinition of '", &full, b"'"]);
        }
        if !usage.has(Word::Static) {
            body.members.push(Member { name, kind: made, semantic: marks.semantic, usage });
            return Ok(());
        }
        let initial = initial.and_then(|value| self.implicit(value, &made, shaped, None));
        let long = self.qualified(&full);
        let number = self.keep(Variable {
            name: long.clone(),
            register: self.bound(&marks, &made),
            kind: made,
            usage,
            home: Home::Global(None),
            initial: initial.map(|value| Rc::new(Initial::One(value))),
            semantic: marks.semantic,
            offset: None,
            place: token.place,
        });
        self.scopes.put(long, Symbol::Variable(number));
        body.statics.push((name, number));
        Ok(())
    }
}

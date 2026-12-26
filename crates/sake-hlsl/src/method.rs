//! 構造体の関数: 宣言、後から読む中身、外に書かれた中身、呼び出し。

use std::rc::Rc;

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::{Kind as Lexeme, Place, Token};
use crate::declare::Head;
use crate::kinds::{Kind, Struct, Type};
use crate::reader::{Halt, ending, span};
use crate::scope::Symbol;
use crate::shapes;
use crate::tree::{Attribute, Expr, Function, Home, Node, Variable};
use crate::usage::{Usage, Word};
use crate::{Compiler, Maybe};

/// 構造体を閉じてから読む、関数の中身。
#[derive(Debug)]
pub(super) struct Later {
    /// 関数の番号。
    number: usize,
    /// `{` から `}` までの字句。
    tokens: Vec<Token>,
}

impl Struct {
    /// 誤りの文に書く、要素や関数の名前。
    ///
    /// # 契約
    /// - 後: 誤りの文に書く、要素や関数の名前 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Vec<u8>)]
    pub(super) fn titled(&self, name: &[u8]) -> Vec<u8> {
        let own: &[u8] = if self.name.is_empty() { b"<unnamed>" } else { &self.name };
        [own, b"::", name].concat()
    }

    /// 継いだ `interface`。
    ///
    /// # 契約
    /// - 後: 書かれた順の、`interface` だけの並び @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self) -> Vec<Rc<Struct>>)]
    fn interfaces(&self) -> Vec<Rc<Struct>> {
        let mut own = Vec::new();
        for base in &self.bases {
            if base.word == "interface" {
                own.push(Rc::clone(base));
            }
        }
        own
    }

    /// 名前 `name` の関数の番号。無ければ、継いだ構造体から探す。
    ///
    /// # 契約
    /// - 後: 名前 `name` の関数の番号。無ければ、継いだ構造体から探す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Vec<usize>)]
    pub(super) fn methods(&self, name: &[u8]) -> Vec<usize> {
        let own = self.body.named(name);
        if !own.is_empty() {
            return own;
        }
        self.bases.iter().map(|base| base.methods(name)).find(|all| !all.is_empty()).absent_default(Absent::NotFound)
    }

    /// 名前 `name` の、`interface` のものでない関数の番号。
    ///
    /// # 契約
    /// - 後: 名前 `name` の、`interface` のものでない関数の番号 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Vec<usize>)]
    fn concrete(&self, name: &[u8]) -> Vec<usize> {
        let mut own = self.body.named(name);
        if own.is_empty() {
            for base in &self.bases {
                if base.word != "interface" {
                    own.extend(base.concrete(name));
                }
            }
        }
        own
    }

    /// `other` か、それを継いだものか。
    ///
    /// # 契約
    /// - 後: `other` か、それを継いだものなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Rc<Self>, &Rc<Self>) -> bool)]
    pub(super) fn is(self: &Rc<Self>, other: &Rc<Self>) -> bool {
        self == other || self.bases.iter().any(|base| base.is(other))
    }
}

impl Compiler {
    /// 構造体の中の関数。名前 `token` の後ろの `(` から読む。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 構造体の中の関数。名前 `token` の後ろの `(` から読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Rc<Struct>, &Head, Token, Vec<Attribute>, &[usize]) -> Result<(usize, Option<Later>), Halt>)]
    pub(super) fn declared(
        &mut self,
        owner: &Rc<Struct>,
        head: &Head,
        token: Token,
        attributes: Vec<Attribute>,
        known: &[usize],
    ) -> Result<(usize, Option<Later>), Halt> {
        let name = self.read.text(&token).to_vec();
        let full = owner.titled(&name);
        let (mut function, place) = self.heading(head, token, &full, full.clone())?;
        self.scopes.close();
        self.fits_function(&name, head, token);
        let abstracted = owner.word == "interface";
        let fixed = head.usage.has(Word::Static);
        if abstracted && fixed {
            self.wrong(token.place, "X3105", &[b"'", &name, b"': interface methods cannot be static"]);
        }
        let bodied = self.read.at(b"{")?;
        if abstracted && bodied {
            self.wrong(place, "X3106", &[b"'", &full, b"': interface methods cannot have bodies"]);
        }
        self.settle()?;
        function.attributes = attributes;
        function.bodied = bodied;
        function.owner = Some(Rc::clone(owner));
        function.fixed = fixed;
        for number in owner.interfaces().iter().flat_map(|base| base.methods(&name)) {
            if let Some(own) = self.program.functions.get(number)
                && own.result != function.result
                && self.signature(&own.parameters) == self.signature(&function.parameters)
            {
                self.wrong(token.place, "X3109", &[b"'", &full, b"': return type does not match overridden method"]);
            }
        }
        let number = self.placed(known, function, token.place, bodied);
        let later = if bodied {
            let tokens = self.braces()?;
            Some(Later { number, tokens })
        } else {
            self.expect(b";")?;
            None
        };
        self.settle()?;
        Ok((number, later))
    }

    /// `{` から、対になる `}` までの字句。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `{` から、対になる `}` までの字句 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<Vec<Token>, Halt>)]
    fn braces(&mut self) -> Result<Vec<Token>, Halt> {
        let (mut all, mut depth) = (Vec::new(), 0_usize);
        loop {
            if self.read.glance(0)?.kind == Lexeme::End {
                return Err(self.unexpected());
            }
            if self.read.at(b"{")? {
                depth = depth.saturating_add(1);
            }
            let close = self.read.at(b"}")?;
            all.push(self.read.read_on()?);
            if close {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Ok(all);
                }
            }
        }
    }

    /// 溜めておいた中身を読む。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 溜めておいた中身を読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Vec<Later>) -> Result<(), Halt>)]
    pub(super) fn bodies(&mut self, all: Vec<Later>) -> Result<(), Halt> {
        for own in all {
            let Some(function) = self.program.functions.get(own.number).cloned() else { continue };
            let Some(owner) = function.owner else { continue };
            let last = self.read.last;
            self.read.replay(own.tokens);
            let this = self.frame(&owner, function.fixed);
            self.scopes.open();
            for number in function.parameters {
                if let Some(name) = self.program.variables.get(number).map(|variable| variable.name.clone()) {
                    self.scopes.put(name, Symbol::Variable(number));
                }
            }
            self.filled(own.number, this)?;
            self.read.last = last;
        }
        Ok(())
    }

    /// 関数 `number` の中身を読み、要素と引数の名前の表を閉じる。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 関数 `number` の中身を読み、要素と引数の名前の表を閉じる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    // Flux の内部エラーでこの関数の中身は読めないので、署名だけを与える。
    #[flux_rs::trusted]
    #[flux_rs::spec(fn(&mut Self, usize, Option<usize>) -> Result<(), Halt>)]
    fn filled(&mut self, number: usize, this: Option<usize>) -> Result<(), Halt> {
        if let Some(own) = self.program.functions.get_mut(number) {
            own.this = this;
        }
        self.braced(number)?;
        self.scopes.close();
        Ok(())
    }

    /// 構造体の要素の名前の表を開く。答えは `this` の変数。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 構造体の要素の名前の表を開く。答えは `this` の変数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Rc<Struct>, bool) -> Option<usize>)]
    fn frame(&mut self, owner: &Rc<Struct>, fixed: bool) -> Option<usize> {
        self.scopes.open();
        for member in owner.members() {
            self.scopes.put(member.name.clone(), Symbol::Member);
        }
        self.shared(owner);
        if fixed {
            return None;
        }
        let number = self.keep(Variable {
            name: b"this".to_vec(),
            kind: Kind::Struct(Rc::clone(owner)).into(),
            usage: Usage::default(),
            home: Home::This,
            initial: None,
            semantic: None,
            register: None,
            offset: None,
            place: self.read.last,
        });
        self.scopes.put(b"this".to_vec(), Symbol::Variable(number));
        Some(number)
    }

    /// 構造体の `static` の変数を名前の表に置く。
    ///
    /// # 契約
    /// - 後: 構造体の `static` の変数を名前の表に置く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Struct) -> ())]
    fn shared(&mut self, owner: &Struct) {
        for base in &owner.bases {
            self.shared(base);
        }
        for (name, number) in owner.statics() {
            self.scopes.put(name.clone(), Symbol::Variable(*number));
        }
    }

    /// `構造体::名前` を、構造体と名前に分ける。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: `構造体::名前` を、構造体と名前に分ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Option<(Rc<Struct>, Vec<u8>)>)]
    pub(super) fn split(&self, name: &[u8]) -> Option<(Rc<Struct>, Vec<u8>)> {
        let at = name.windows(2).rposition(|pair| pair == b"::")?;
        let (head, last) = (name.get(..at)?, name.get(at.saturating_add(2)..)?);
        match self.lookup(head)? {
            Symbol::Type(kind) => Some((Rc::clone(kind.as_struct()?), last.to_vec())),
            Symbol::Variable(_) | Symbol::Function(_) | Symbol::Member | Symbol::Other => None,
        }
    }

    /// 構造体の外に書かれた、関数 `構造体::名前` の中身。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 構造体の外に書かれた、関数 `構造体::名前` の中身 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    // Flux の内部エラーでこの関数の中身は読めないので、署名だけを与える。
    #[flux_rs::trusted]
    #[flux_rs::spec(fn(&mut Self, (Rc<Struct>, Vec<u8>), &Head, Token, Vec<Attribute>) -> Result<(), Halt>)]
    pub(super) fn outside(&mut self, class: (Rc<Struct>, Vec<u8>), head: &Head, token: Token, attributes: Vec<Attribute>) -> Result<(), Halt> {
        let (owner, name) = class;
        let full = owner.titled(&name);
        let skipped = self.read.text(&token).len().saturating_sub(name.len());
        let first = token.place.first.saturating_add(sake_num::len32(skipped).absent(Absent::OutOfRange, 0));
        let from = Place { first, ..token.place };
        let known = owner.body.named(&name);
        if known.is_empty() {
            self.wrong(from, "X3098", &[b"'", &full, b"': method not found in class"]);
            return Err(Halt::End);
        }
        self.expect(b"(")?;
        let fixed = head.usage.has(Word::Static);
        let this = self.frame(&owner, fixed);
        self.scopes.open();
        let parameters = self.guarded(|own| own.parameters(&full))?.absent_default(Absent::Omitted);
        let place = span(from, self.read.last);
        let semantic = self.trailer()?;
        let bodied = self.read.at(b"{")?;
        let given = self.signature(&parameters);
        let found = known.into_iter().find(|&number| {
            self.program.functions.get(number).is_some_and(|own| self.signature(&own.parameters) == given)
        });
        let own = found.and_then(|number| Some((number, self.program.functions.get(number)?.clone())));
        let Some((number, own)) = own else {
            self.wrong(place, "X3126", &[&full, b" did not match any prototype in the class"]);
            return Err(Halt::End);
        };
        if !bodied {
            self.wrong(place, "X3127", &[&full, b" cannot be redeclared"]);
        } else if own.bodied {
            self.wrong(place, "X3003", &[b"redefinition of '", &full, b"'"]);
            self.wrong(place, "X3126", &[&full, b" did not match any prototype in the class"]);
        } else if own.result != head.kind {
            self.wrong(place, "X3068", &[b"'", &full, b"': function return value differs from prototype"]);
        } else if own.fixed != fixed {
            self.wrong(place, "X3068", &[b"'", &full, b"': 'static' mismatch between declaration and definition"]);
        }
        self.settle()?;
        if let Some(kept) = self.program.functions.get_mut(number) {
            *kept = Function { parameters, closing: span(ending(from), semantic.as_ref().map(|own| own.place).absent(Absent::Omitted, place)), semantic: semantic.or(own.semantic), attributes, bodied, place: from, ..own };
        }
        self.filled(number, this)
    }

    /// 構造体の外に書かれた、`static` の変数 `構造体::名前`。`name` にその形の名前を渡す。
    ///
    /// # 契約
    /// - 後: 構造体の外に書かれた、`static` の変数 `構造体::名前`。`name` にその形の名前を渡す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8], &Type, Option<crate::tree::Initial>, Place) -> ())]
    pub(super) fn given_outside(&mut self, name: &[u8], kind: &Type, initial: Option<crate::tree::Initial>, place: Place) {
        let quoted = [b"'", name, b"': "].concat();
        let Some((owner, last)) = self.split(name) else {
            return self.wrong(place, "X3100", &[&quoted, b"static member not found in class"]);
        };
        let Some(number) = owner.statics().iter().find(|own| own.0 == last).map(|own| own.1) else {
            let text: &[u8] = if owner.members().iter().any(|member| member.name == last) {
                b"member not a static variable"
            } else {
                b"static member not found in class"
            };
            return self.wrong(place, "X3100", &[&quoted, text]);
        };
        let Some(variable) = self.program.variables.get_mut(number) else { return };
        if variable.kind.kind != kind.kind {
            return self.wrong(place, "X3101", &[&quoted, b"declaration type differs from definition type"]);
        }
        variable.initial = initial.map(Rc::new);
    }

    /// `interface` の関数を全部持つか確かめる。
    ///
    /// # 契約
    /// - 後: `interface` の関数を全部持つか確かめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Rc<Struct>, Place) -> ())]
    pub(super) fn implemented(&mut self, owner: &Rc<Struct>, place: Place) {
        if owner.word == "interface" {
            return;
        }
        for (name, number) in owner.interfaces().iter().flat_map(|base| base.functions().to_vec()) {
            let Some(own) = self.program.functions.get(number) else { continue };
            let (signature, full) = (self.signature(&own.parameters), own.name.clone());
            let found = owner.concrete(&name).into_iter().any(|other| {
                self.program.functions.get(other).is_some_and(|own| self.signature(&own.parameters) == signature)
            });
            if !found {
                self.wrong(place, "X3108", &[b"'", &owner.name, b"': class does not implement method ", &full]);
            }
        }
    }

    /// 今の関数の `this`。
    ///
    /// # 契約
    /// - 後: 今の関数の `this` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, Place) -> Maybe)]
    pub(super) fn this(&self, place: Place) -> Maybe {
        let number = self.within.and_then(|own| self.program.functions.get(own)?.this)?;
        let kind = self.program.variables.get(number)?.kind.clone();
        Some(Expr { node: Node::Variable(number), kind, place })
    }

    /// 名前だけで呼べる構造体の関数。
    ///
    /// # 契約
    /// - 後: 名前だけで呼べる構造体の関数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Vec<usize>)]
    pub(super) fn nearby(&self, name: &[u8]) -> Vec<usize> {
        if let Some((owner, last)) = self.split(name) {
            return owner.methods(&last);
        }
        let own = self.within.and_then(|number| self.program.functions.get(number)?.owner.clone());
        own.map(|owner| owner.methods(name)).absent_with(Absent::Omitted, Vec::new)
    }

    /// 名前だけの、構造体の関数の呼び出し。
    ///
    /// # 契約
    /// - 後: 名前だけの、構造体の関数の呼び出し @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[usize], Vec<Maybe>, Place) -> Maybe)]
    pub(super) fn implicit_call(&mut self, all: &[usize], arguments: Vec<Maybe>, place: Place) -> Maybe {
        let (number, given) = self.selected(all, arguments, place, "function")?;
        let function = self.program.functions.get(number)?;
        let (full, fixed, owner) = (function.name.clone(), function.fixed, function.owner.clone()?);
        if fixed {
            return self.invoke(number, &full, given, place);
        }
        let this = self.this(place).filter(|own| own.kind.as_struct().is_some_and(|class| class.is(&owner)));
        let Some(this) = this else {
            self.instance(place);
            return None;
        };
        self.sent(this, number, &full, given, place)
    }

    /// 物の要素を、物無しで使ったと書く。
    ///
    /// # 契約
    /// - 後: 物の要素を、物無しで使ったと書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Place) -> ())]
    pub(super) fn instance(&mut self, place: Place) {
        let own = self.within.and_then(|number| self.program.functions.get(number)).map(|own| own.name.clone()).absent_with(Absent::PastEnd, Vec::new);
        self.wrong(place, "X3097", &[b"static method ", &own, b" cannot refer to instance members"]);
    }

    /// 構造体の値 `object` の関数の呼び出し。
    ///
    /// # 契約
    /// - 後: 構造体の値 `object` の関数の呼び出し @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Expr, &[u8], Vec<Maybe>, Place) -> Maybe)]
    pub(super) fn send(&mut self, object: Expr, name: &[u8], arguments: Vec<Maybe>, place: Place) -> Maybe {
        let all = object.kind.as_struct().map(|own| own.methods(name)).absent_with(Absent::Omitted, Vec::new);
        if all.is_empty() {
            self.wrong(place, "X3088", &[object.kind.to_string().as_bytes(), b" does not have method '", name, b"'"]);
            return None;
        }
        let (number, given) = self.selected(&all, arguments, place, "method")?;
        let function = self.program.functions.get(number)?;
        let full = function.name.clone();
        if function.fixed {
            self.wrong(place, "X3099", &[b"'", name, b"': static methods cannot be called on objects"]);
            return None;
        }
        self.sent(object, number, &full, given, place)
    }

    /// 選んだ関数 `number` に `object` を付けて呼び出す式。
    ///
    /// # 契約
    /// - 後: 選んだ関数 `number` に `object` を付けて呼び出す式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Expr, usize, &[u8], Vec<Expr>, Place) -> Maybe)]
    fn sent(&mut self, object: Expr, number: usize, name: &[u8], given: Vec<Expr>, place: Place) -> Maybe {
        let made = self.invoke(number, name, given, place)?;
        let Node::Call(number, passed) = made.node else { return None };
        Some(Expr { node: Node::Send(Box::new(object), number, passed), kind: made.kind, place })
    }

    /// 同じ名前の構造体の関数 `all` から、引数に合うものを選ぶ。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 同じ名前の構造体の関数 `all` から、引数に合うものを選ぶ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[usize], Vec<Maybe>, Place, &str) -> Option<(usize, Vec<Expr>)>)]
    fn selected(&mut self, all: &[usize], arguments: Vec<Maybe>, place: Place, word: &str) -> Option<(usize, Vec<Expr>)> {
        let name = all.first().and_then(|number| self.program.functions.get(*number)).map(|own| own.name.clone())?;
        let count = arguments.len();
        let given: Option<Vec<Expr>> = arguments.into_iter().collect();
        let picked = given.as_ref().map(|given| self.nearest(all, given)).absent(Absent::Omitted, Ok(None));
        match (picked, given) {
            (Ok(Some(number)), Some(given)) => return Some((number, given)),
            (Ok(_), _) => self.wrong(place, "X3013", &[b"'", &name, format!("': no matching {count} parameter {word}").as_bytes()]),
            (Err(()), _) => self.wrong(place, "X3067", &[b"'", &name, b"': ambiguous function call"]),
        }
        None
    }
}

/// `from` の値を `interface` の型 `to` で受け取れるか。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: `from` の値を `interface` の型 `to` で受け取れるか @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&Type, &Type) -> Option<shapes::Fit>)]
pub(super) fn upward(from: &Type, to: &Type) -> Option<shapes::Fit> {
    let wanted = to.as_struct().filter(|own| own.word == "interface")?;
    let found = from.as_struct().is_some_and(|own| own.is(wanted));
    Some(if found { shapes::Fit::Fits { cut: false } } else { shapes::Fit::Never })
}

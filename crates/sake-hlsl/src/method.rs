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
mod calling;
pub(super) use calling::{upward};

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
    #[flux_rs::spec(fn(&Self, &[u8]) -> Vec<u8>)]
    pub(super) fn titled(&self, name: &[u8]) -> Vec<u8> {
        let own: &[u8] = if self.name.is_empty() { b"<unnamed>" } else { &self.name };
        [own, b"::", name].concat()
    }

    /// 継いだ `interface`。
    ///
    /// # 契約
    /// - 後: 書かれた順の、`interface` だけの並び @test(sake::guests d3dcompile::the_default_host_matches_windows)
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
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
    #[flux_rs::spec(fn(&Self, &[u8]) -> Option<(Rc<Struct>, Vec<u8>)>)]
    pub(super) fn split(&self, name: &[u8]) -> Option<(Rc<Struct>, Vec<u8>)> {
        let at = name.windows(2).rposition(|pair| pair == b"::")?;
        let (head, last) = (name.get(..at)?, name.get(at.saturating_add(2)..)?);
        match self.lookup(head)? {
            Symbol::Type(kind) => Some((Rc::clone(kind.as_struct()?), last.to_vec())),
            Symbol::Variable(_) | Symbol::Function(_) | Symbol::Member | Symbol::Other => None,
        }
    }
}

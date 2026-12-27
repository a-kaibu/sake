//! 文を読む。

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::{Kind as Lexeme, Place};
use crate::declare::Head;
use crate::expression::Start;
use crate::kinds::{Kind, Label, Scalar, Type};
use crate::reader::{Halt, span};
use crate::scope::Symbol;
use crate::tree::{Action, Attribute, Expr, Group, Node, Statement};
use crate::usage::{Spot, Word};
use crate::{Compiler, Maybe, words};
mod control;

impl Compiler {
    /// `{ 文 … }`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 新しい名前の範囲で読んだ文の並び @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<Vec<Statement>, Halt>)]
    pub(super) fn block(&mut self) -> Result<Vec<Statement>, Halt> {
        self.expect(b"{")?;
        let mut all = Vec::new();
        while !self.read.eat(b"}")? {
            if self.read.glance(0)?.kind == Lexeme::End {
                return Err(self.unexpected());
            }
            all.push(self.statement()?);
        }
        Ok(all)
    }

    /// 文1つ。文法の誤りがあれば `;` まで飛ばす。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 文1つ。文法の誤りがあれば `;` まで飛ばす @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<Statement, Halt>)]
    pub(super) fn statement(&mut self) -> Result<Statement, Halt> {
        let start = self.read.glance(0)?.place;
        let made = self.attributes().and_then(|attributes| Ok((attributes, self.action()?)));
        match made {
            Ok((attributes, (action, head))) => {
                self.settle()?;
                let place = span(start, self.read.last);
                Ok(Statement { action, attributes, place, head: head.absent(Absent::Omitted, place) })
            }
            Err(Halt::Syntax) => {
                self.read.skip(b";")?;
                Ok(Statement { action: Action::Empty, attributes: Vec::new(), place: start, head: start })
            }
            Err(halt) => Err(halt),
        }
    }

    /// `[ 名前 ( 引数 ) ]` の並び。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `[ 名前 ( 引数 ) ]` の並び @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<Vec<Attribute>, Halt>)]
    pub(super) fn attributes(&mut self) -> Result<Vec<Attribute>, Halt> {
        let mut all = Vec::new();
        while self.read.at(b"[")? {
            let start = self.read.read_on()?.place;
            if self.read.eat(b"]")? {
                continue;
            }
            let token = self.declarator()?;
            let name = self.read.text(&token).to_vec();
            let mut arguments = Vec::new();
            if self.read.eat(b"(")? {
                loop {
                    arguments.extend(self.assignment(Start::Tight)?);
                    if !self.read.eat(b",")? {
                        break;
                    }
                }
                self.expect(b")")?;
            }
            self.expect(b"]")?;
            all.push(Attribute { name, arguments, place: span(start, self.read.last) });
        }
        Ok(all)
    }

    /// 文の中身と、条件を持つ文なら頭の位置。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 文の中身と、条件を持つ文なら頭の位置 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<(Action, Option<Place>), Halt>)]
    fn action(&mut self) -> Result<(Action, Option<Place>), Halt> {
        let token = self.read.glance(0)?;
        if token.kind != Lexeme::Word {
            if self.read.eat(b";")? {
                return Ok((Action::Empty, None));
            }
            if self.read.at(b"{")? {
                self.scopes.open();
                let body = self.block()?;
                self.scopes.close();
                return Ok((Action::Block(body), None));
            }
            return Ok((self.plain()?, None));
        }
        let head = |own: &Self| Some(span(token.place, own.read.last));
        let made = match self.read.text(&token) {
            b"if" => return self.branch(),
            b"for" => return self.iterate(),
            b"while" => {
                self.read.read_on()?;
                let test = self.test(Tested::Loop)?;
                let head = head(self);
                let body = self.statement()?;
                return Ok((test.map(|test| Action::While(test, Box::new(body))).absent(Absent::Omitted, Action::Empty), head));
            }
            b"do" => {
                self.read.read_on()?;
                let mut body = self.statement()?;
                let (test, head) = loop {
                    match self.until() {
                        Ok(test) => break test,
                        Err(Halt::Syntax) => {
                            self.read.skip(b";")?;
                            body.action = Action::Empty;
                        }
                        Err(halt) => return Err(halt),
                    }
                };
                return Ok((test.map(|test| Action::Do(Box::new(body), test)).absent(Absent::Omitted, Action::Empty), Some(head)));
            }
            b"switch" => return self.switch(),
            b"return" => self.give(token.place),
            b"break" => self.bare(Action::Break),
            b"continue" => self.bare(Action::Continue),
            b"discard" => self.bare(Action::Discard),
            b"typedef" => self.alias().map(|()| Action::Empty),
            _ => self.plain(),
        };
        Ok((made?, None))
    }

    /// 語1つと `;`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 語1つと `;` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Action) -> Result<Action, Halt>)]
    fn bare(&mut self, action: Action) -> Result<Action, Halt> {
        self.read.read_on()?;
        self.expect(b";")?;
        Ok(action)
    }

    /// 式か宣言。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 式か宣言 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<Action, Halt>)]
    fn plain(&mut self) -> Result<Action, Halt> {
        if self.declares()? {
            return self.local();
        }
        let value = self.expression(Start::Loose)?;
        self.expect(b";")?;
        Ok(value.map(Action::Express).absent(Absent::Omitted, Action::Empty))
    }

    /// 宣言が始まるか。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 宣言が始まるか @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<bool, Halt>)]
    fn declares(&mut self) -> Result<bool, Halt> {
        let token = self.read.glance(0)?;
        let text = self.read.text(&token).to_vec();
        if let Some(word) = Word::of(&text).filter(|word| word.allowed(Spot::Local)) {
            let next = self.read.glance(1)?;
            let plain = !words::reserved(&text);
            return Ok(!plain || (next.kind == Lexeme::Word && word.allowed(Spot::Local) && self.lookup(&text).is_none()));
        }
        Ok(self.type_ahead(0)? && !self.maker_ahead(0)?)
    }

    /// `do` の文の後ろの `while ( 条件 ) ;`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `do` の文の後ろの `while ( 条件 ) ;` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<(Maybe, Place), Halt>)]
    fn until(&mut self) -> Result<(Maybe, Place), Halt> {
        let start = self.expect(b"while")?.place;
        let test = self.test(Tested::Loop)?;
        let head = span(start, self.read.last);
        self.expect(b";")?;
        Ok((test, head))
    }

    /// 関数の中の変数の宣言。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 関数の中の変数の宣言 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<Action, Halt>)]
    fn local(&mut self) -> Result<Action, Halt> {
        let made = self.read.at(b"struct")? || self.read.at(b"class")? || self.read.at(b"interface")?;
        let (usage, kind) = self.specifier(Spot::Local)?;
        if made && self.read.eat(b";")? {
            return Ok(Action::Empty);
        }
        let first = self.declarator()?;
        Ok(Action::Declare(self.variables(&Head { usage, kind }, first)?))
    }

    /// `( 条件 )`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 真偽に変えた条件の式。誤りがあれば無い @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Tested) -> Result<Maybe, Halt>)]
    fn test(&mut self, what: Tested) -> Result<Maybe, Halt> {
        self.expect(b"(")?;
        let test = self.expression(Start::Tight)?;
        self.expect(b")")?;
        let Some(test) = test else {
            self.settle()?;
            return Ok(None);
        };
        self.scalar(&test, what);
        Ok(Some(Self::shaped(test, Scalar::Bool, crate::kinds::Shape::One)))
    }

    /// 1つの数になるか。
    ///
    /// # 契約
    /// - 後: 1つの数になるか @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Expr, Tested) -> ())]
    fn scalar(&mut self, test: &Expr, what: Tested) {
        if test.kind.as_number().is_none_or(|number| !crate::shapes::single(number.shape)) {
            match what {
                Tested::If => self.wrong(test.place, "X3019", &[b"if statement conditional expressions must evaluate to a scalar"]),
                Tested::Loop => self.wrong(test.place, "X3019", &[b"scalar value expected"]),
            }
        }
    }
}

/// 1つの数を求める場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tested {
    /// `if`
    If,
    /// 繰り返しと `switch`。
    Loop,
}

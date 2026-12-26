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

impl Compiler {
    /// `{ 文 … }`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 新しい名前の範囲で読んだ文の並び @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Expr, Tested) -> ())]
    fn scalar(&mut self, test: &Expr, what: Tested) {
        if test.kind.as_number().is_none_or(|number| !crate::shapes::single(number.shape)) {
            match what {
                Tested::If => self.wrong(test.place, "X3019", &[b"if statement conditional expressions must evaluate to a scalar"]),
                Tested::Loop => self.wrong(test.place, "X3019", &[b"scalar value expected"]),
            }
        }
    }

    /// `if`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 条件と、二つの枝の文 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<(Action, Option<Place>), Halt>)]
    fn branch(&mut self) -> Result<(Action, Option<Place>), Halt> {
        let start = self.read.read_on()?.place;
        let test = self.test(Tested::If)?;
        let head = Some(span(start, self.read.last));
        self.settle()?;
        let then = self.statement()?;
        let other = if self.read.eat(b"else")? { Some(Box::new(self.statement()?)) } else { None };
        Ok((test.map(|test| Action::If(test, Box::new(then), other)).absent(Absent::Omitted, Action::Empty), head))
    }

    /// `for`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 初めの文・条件・進める式・本体を持つ繰り返しの文 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<(Action, Option<Place>), Halt>)]
    fn iterate(&mut self) -> Result<(Action, Option<Place>), Halt> {
        let from = self.read.read_on()?.place;
        self.expect(b"(")?;
        let start = self.read.glance(0)?.place;
        let action = if self.read.eat(b";")? { Action::Empty } else { self.plain()? };
        let place = span(start, self.read.last);
        let first = Statement { action, attributes: Vec::new(), place, head: place };
        let test = if self.read.at(b";")? { None } else { self.expression(Start::Tight)? };
        self.expect(b";")?;
        if let Some(test) = &test {
            self.scalar(test, Tested::Loop);
        }
        let step = if self.read.at(b")")? { None } else { self.expression(Start::Tight)? };
        self.expect(b")")?;
        let head = Some(span(from, self.read.last));
        self.settle()?;
        let body = self.statement()?;
        let test = test.map(|test| Self::shaped(test, Scalar::Bool, crate::kinds::Shape::One));
        Ok((Action::For(Box::new(first), test, step, Box::new(body)), head))
    }

    /// `switch`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 選ぶ整数の式と、名札ごとの文の組 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<(Action, Option<Place>), Halt>)]
    fn switch(&mut self) -> Result<(Action, Option<Place>), Halt> {
        let start = self.read.read_on()?.place;
        self.expect(b"(")?;
        let choice = self.expression(Start::Tight)?;
        self.expect(b")")?;
        let head = Some(span(start, self.read.last));
        self.expect(b"{")?;
        let mut groups: Vec<Group> = Vec::new();
        self.scopes.open();
        loop {
            let from = self.read.glance(0)?.place;
            if self.read.at(b"case")? || self.read.at(b"default")? {
                match self.case() {
                    Ok(label) => Self::label(&mut groups, label),
                    Err(Halt::Syntax) if !groups.is_empty() => self.read.skip(b";")?,
                    Err(halt) => return Err(halt),
                }
            } else if groups.is_empty() {
                return Err(self.unexpected());
            } else if self.read.at(b"}")? && groups.last().is_some_and(|group| group.body.is_empty()) {
                self.unexpected();
                self.read.skip(b";")?;
                let body = vec![Statement { action: Action::Empty, attributes: Vec::new(), place: from, head: from }];
                groups.push(Group { labels: Vec::new(), last: from, body });
            } else if self.read.eat(b"}")? {
                break;
            } else if self.read.glance(0)?.kind == Lexeme::End {
                return Err(self.unexpected());
            } else {
                let one = self.statement()?;
                if let Some(group) = groups.last_mut() {
                    group.body.push(one);
                    group.last = self.read.last;
                }
            }
        }
        self.scopes.close();
        let Some(choice) = choice else { return Ok((Action::Empty, head)) };
        self.scalar(&choice, Tested::Loop);
        Ok((Action::Switch(choice, groups), head))
    }

    /// `case 値 :` か `default :`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 書かれた値だけの名札の値か、`default` の印。同じ名札が前にあれば誤りを書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<(Option<Expr>, Place), Halt>)]
    fn case(&mut self) -> Result<(Option<Expr>, Place), Halt> {
        let from = self.read.glance(0)?.place;
        if self.read.eat(b"default")? {
            self.expect(b":")?;
            return Ok((None, span(from, self.read.last)));
        }
        self.read.read_on()?;
        let label = self.expression(Start::Tight)?;
        self.expect(b":")?;
        let place = span(from, self.read.last);
        if let Some(label) = &label
            && self.constant(label).is_none()
        {
            if label.kind.uniform || label.kind.as_number().is_none() {
                self.wrong(label.place, "X3020", &[b"non-numeric case expression"]);
                return Err(Halt::End);
            }
            self.wrong(label.place, "X3020", &[b"literal expression expected"]);
        }
        Ok((label, place))
    }

    /// 名札を足す。前の名札の後ろに文があれば、新しい組にする。
    ///
    /// # 契約
    /// - 後: 名札を足す。前の名札の後ろに文があれば、新しい組にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: groups
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Vec<Group>, (Option<Expr>, Place)) -> ())]
    fn label(groups: &mut Vec<Group>, label: (Option<Expr>, Place)) {
        match groups.last_mut().filter(|group| group.body.is_empty()) {
            Some(group) => group.labels.push(label),
            None => groups.push(Group { last: label.1, labels: vec![label], body: Vec::new() }),
        }
    }

    /// `return`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 関数の答えの型に変えた値を持つ文 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Place) -> Result<Action, Halt>)]
    fn give(&mut self, start: Place) -> Result<Action, Halt> {
        self.read.read_on()?;
        let value = if self.read.at(b";")? { None } else { self.expression(Start::Tight)? };
        self.expect(b";")?;
        let place = span(start, self.read.last);
        let Some(own) = self.within.and_then(|number| self.program.functions.get(number)) else { return Err(Halt::End) };
        let (name, wanted) = (own.name.clone(), Type { constant: false, uniform: false, ..own.result.clone() });
        let void = matches!(wanted.kind, Kind::Void);
        let Some(value) = value else {
            if !void {
                self.wrong(place, "X3080", &[b"'", &name, b"': function must return a value"]);
            }
            return Ok(Action::Return(None));
        };
        if void {
            self.wrong(place, "X3079", &[b"'", &name, b"': void functions cannot return a value"]);
            return Ok(Action::Return(None));
        }
        if matches!(value.node, Node::Comma(..)) {
            self.warn(place, "X3081", &[b"potentially unintended use of a comma expression in a return statement"]);
        }
        Ok(Action::Return(self.implicit(value, &wanted, place, None)))
    }

    /// `typedef 型 名前, … ;`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 書かれた名前が、型の別の名前として範囲に置かれる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Halt>)]
    pub(super) fn alias(&mut self) -> Result<(), Halt> {
        self.read.read_on()?;
        while matches!(self.read.glance(0)?, token if Word::of(self.read.text(&token)) == Some(Word::Precise)) {
            self.read.read_on()?;
        }
        self.ready_type(Spot::Bare)?;
        let (_, kind) = self.specifier(Spot::Bare)?;
        loop {
            let token = self.declarator()?;
            let name = self.read.text(&token).to_vec();
            let own = self.dimensions(kind.clone())?.kind;
            if self.fresh(&name, token.place) {
                let label = Label::Alias(name.as_slice().into());
                let full = if self.within.is_some() { name } else { self.qualified(&name) };
                self.scopes.put(full, Symbol::Type(Type { label, ..own }));
            }
            if !self.read.eat(b",")? {
                self.expect(b";")?;
                return self.settle();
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

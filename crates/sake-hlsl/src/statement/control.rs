//! 分岐と繰り返しの文。
use super::*;

impl Compiler {
    /// `if`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 条件と、二つの枝の文 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<(Action, Option<Place>), Halt>)]
    pub(super) fn branch(&mut self) -> Result<(Action, Option<Place>), Halt> {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<(Action, Option<Place>), Halt>)]
    pub(super) fn iterate(&mut self) -> Result<(Action, Option<Place>), Halt> {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<(Action, Option<Place>), Halt>)]
    pub(super) fn switch(&mut self) -> Result<(Action, Option<Place>), Halt> {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<(Option<Expr>, Place), Halt>)]
    pub(super) fn case(&mut self) -> Result<(Option<Expr>, Place), Halt> {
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
    #[flux_rs::spec(fn(&mut Vec<Group>, (Option<Expr>, Place)) -> ())]
    pub(super) fn label(groups: &mut Vec<Group>, label: (Option<Expr>, Place)) {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Place) -> Result<Action, Halt>)]
    pub(super) fn give(&mut self, start: Place) -> Result<Action, Halt> {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Halt>)]
    pub(crate) fn alias(&mut self) -> Result<(), Halt> {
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

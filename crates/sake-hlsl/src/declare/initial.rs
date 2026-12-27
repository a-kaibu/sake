//! 初めの値と注釈。
use super::*;

impl Compiler {
    /// `= 値` か `{ 状態 }`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 書かれた初めの値を、変数の型に変えたもの。型の並びの長さが書かれていなければ、値の数で決める @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, kind — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &[u8], &mut Type, Place, &Shaped) -> Result<Option<Initial>, Halt>)]
    pub(super) fn initial(&mut self, name: &[u8], kind: &mut Type, from: Place, shape: &Shaped) -> Result<Option<Initial>, Halt> {
        if self.read.at(b"{")? {
            self.settings()?;
            return Ok(Some(Initial::States));
        }
        if !self.read.eat(b"=")? {
            return Ok(None);
        }
        if self.read.at(b"sampler_state")? {
            self.read.read_on()?;
            self.settings()?;
            return Ok(Some(Initial::States));
        }
        if self.read.at(b"{")? {
            return self.listed(name, kind, from, shape.open);
        }
        let Some(value) = self.assignment(Start::Tight)? else { return Ok(None) };
        let place = span(from, self.read.last);
        if let crate::tree::Node::Comma(left, right) = &value.node {
            self.warn(span(left.place, right.place), "X3081", &[b"potentially unintended use of a comma expression in a variable initializer"]);
        }
        if !shape.sound {
            return Ok(None);
        }
        let value = self.implicit(value, kind, place, None);
        if self.within.is_none() {
            self.literal(name, kind, value.as_ref(), place);
        }
        Ok(value.map(Initial::One))
    }

    /// 大域の変数の初めの値が、書かれた値だけで決まるか。
    ///
    /// # 契約
    /// - 後: 大域の変数の初めの値が、書かれた値だけで決まるか @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u8], &Type, Option<&Expr>, Place) -> ())]
    pub(super) fn literal(&mut self, name: &[u8], kind: &Type, value: Option<&Expr>, place: Place) {
        let Some(value) = value else { return };
        self.fixed(kind, place);
        if kind.uniform && !self.steady(value) {
            self.wrong(place, "X3011", &[b"'", name, b"': initial value must be a literal expression"]);
        }
    }

    /// 外から値を決める `const` の変数に、初めの値を書いた警告。
    ///
    /// # 契約
    /// - 後: 外から値を決める `const` の変数に、初めの値を書いた警告 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Type, Place) -> ())]
    pub(super) fn fixed(&mut self, kind: &Type, place: Place) {
        if kind.uniform && kind.constant && !self.old {
            let text = "Initializer used on a global 'const' variable. This requires setting an external constant. \
                        If a literal is desired, use 'static const' instead.";
            self.warn(place, "X3207", &[text.as_bytes()]);
        }
    }

    /// 波括弧の値。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 波括弧の値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, kind — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &[u8], &mut Type, Place, Place) -> Result<Option<Initial>, Halt>)]
    pub(super) fn listed(&mut self, name: &[u8], kind: &mut Type, from: Place, open: Place) -> Result<Option<Initial>, Halt> {
        let Some(pieces) = self.list()? else { return Ok(None) };
        let place = span(from, self.read.last);
        let given: usize = pieces.iter().map(|piece| Self::units(&piece.kind)).sum();
        if let Some((inner, 0)) = kind.as_array() {
            let one = Self::units(inner).max(1);
            if given.checked_rem(one) != Some(0) {
                let place = span(open, self.read.last);
                self.wrong(place, "X3075", &[b"'", name, b"': implicit array type does not match initial value"]);
                return Ok(None);
            }
            let count = given.checked_div(one).and_then(sake_num::len32).absent(Absent::DividedByZero, 0);
            kind.kind = Kind::Array(Rc::clone(inner), count);
        }
        if given != Self::units(kind) {
            self.wrong(place, "X3017", &[b"'", name, b"': initializer does not match type"]);
            return Ok(None);
        }
        if self.within.is_none() {
            self.fixed(kind, place);
        }
        Ok(Some(Initial::List(pieces)))
    }

    /// `{ 値, … }` を平らにする。値の決まらないものがあれば無い。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`。値の決まらないものがあれば `Ok(None)`
    /// - 後: `{ 値, … }` を平らにする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<Pieces>, Halt>)]
    pub(super) fn list(&mut self) -> Result<Option<Pieces>, Halt> {
        self.expect(b"{")?;
        let mut all = Some(Vec::new());
        loop {
            let part = if self.read.at(b"{")? { self.list()? } else { self.assignment(Start::Tight)?.map(|value| vec![value]) };
            all = all.zip(part).map(|(mut all, part)| {
                all.extend(part);
                all
            });
            if self.read.eat(b"}")? {
                return Ok(all);
            }
            if !self.read.at(b",")? {
                return Err(self.unexpected());
            }
            self.read.read_on()?;
            if self.read.eat(b"}")? {
                return Ok(all);
            }
        }
    }

    /// 型の持つ、数と物の個数。
    ///
    /// # 契約
    /// - 後: 型の持つ、数と物の個数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Type) -> usize)]
    pub(crate) fn units(kind: &Type) -> usize {
        match &kind.kind {
            Kind::Number(number) => usize::from(number.shape.size()),
            Kind::Struct(shape) => shape.members().iter().map(|member| Self::units(&member.kind)).fold(0, usize::saturating_add),
            Kind::Array(inner, count) => Self::units(inner).saturating_mul(sake_num::host_len(*count)),
            Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) => 1,
        }
    }

    /// `< 型 名前 = 値; … >`。あれば真。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 注釈があったかの真偽 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<bool, Halt>)]
    pub(crate) fn annotations(&mut self) -> Result<bool, Halt> {
        if !self.read.eat(b"<")? {
            return Ok(false);
        }
        while !self.read.eat(b">")? {
            let (_, kind) = self.specifier(super::super::usage::Spot::Global)?;
            let token = self.declarator()?;
            let name = self.read.text(&token).to_vec();
            let shape = self.dimensions(kind)?;
            let mut kind = shape.kind.clone();
            self.marks()?;
            let own = self.within.take();
            let initial = self.initial(&name, &mut kind, token.place, &shape);
            self.within = own;
            if initial?.is_none() {
                let place = if self.read.last == token.place { token.place } else { span(token.place, self.read.last) };
                self.wrong(place, "X3012", &[b"'", &name, b"': missing value"]);
                self.settle()?;
            }
            self.expect(b";")?;
        }
        Ok(true)
    }
}

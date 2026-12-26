//! 変数の宣言。

use std::rc::Rc;

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::{Kind as Lexeme, Place, Token};
use crate::expression::Start;
use crate::kinds::{Kind, Scalar, Semantic, Shape, Type};
use crate::reader::{Cut, Halt, span};
use crate::scope::Symbol;
use crate::tree::{Expr, Home, Initial, Variable};
use crate::specifier::Shaped;
use crate::usage::{Usage, Word};
use crate::{Compiler, Refusal, words};

/// 名前の後ろの `:` に書かれたもの。
#[derive(Clone, Debug, Default)]
pub(super) struct Marks {
    /// 意味の名前。
    pub(super) semantic: Option<Semantic>,
    /// 書かれた順の置き場所。
    pub(super) registers: Vec<crate::tree::Register>,
    /// `packoffset` の位置。
    pub(super) offset: Option<Offset>,
    /// 書かれた範囲。
    pub(super) place: Option<Place>,
}

/// `packoffset` に書かれた位置。
#[derive(Clone, Debug)]
pub(super) struct Offset {
    /// レジスタの番号。
    pub(super) number: u32,
    /// 成分。書き方が誤りなら無い。
    pub(super) part: Option<u32>,
    /// 書かれた文。
    pub(super) text: Vec<u8>,
    /// 番号の位置。
    pub(super) place: Place,
}

/// 宣言の頭。
#[derive(Clone, Debug)]
pub(super) struct Head {
    /// 指定。
    pub(super) usage: Usage,
    /// 型。
    pub(super) kind: Type,
}

/// 初めの値を平らにした1つ。
type Pieces = Vec<Expr>;

impl Compiler {
    /// 宣言する名前を取る。使えない語なら文法の誤り。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 宣言する名前を取る。使えない語なら文法の誤り @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<Token, Halt>)]
    pub(super) fn declarator(&mut self) -> Result<Token, Halt> {
        let token = self.read.glance(0)?;
        if token.kind != Lexeme::Word || words::reserved(self.read.text(&token)) {
            return Err(self.unexpected());
        }
        self.read.read_on()
    }

    /// 名前 `name` がもう使われていれば誤りを書く。
    ///
    /// # 契約
    /// - 後: 名前 `name` がもう使われていれば誤りを書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8], Place) -> bool)]
    pub(super) fn fresh(&mut self, name: &[u8], place: Place) -> bool {
        let taken = self.scopes.own(name).is_some() || (self.scopes.outermost() && words::number(name).is_some() && self.scopes.find(name).is_none());
        if taken {
            self.wrong(place, "X3003", &[b"redefinition of '", name, b"'"]);
        }
        !taken
    }

    /// 頭 `head` の後ろの、変数の並びを `;` まで読む。初めの名前は `first`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 頭 `head` の後ろの、変数の並びを `;` まで読む。初めの名前は `first` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Head, Token) -> Result<Vec<usize>, Halt>)]
    pub(super) fn variables(&mut self, head: &Head, first: Token) -> Result<Vec<usize>, Halt> {
        let (mut made, mut token) = (Vec::new(), first);
        loop {
            if let Some(number) = self.variable_of(head, token)? {
                made.push(number);
            }
            self.settle()?;
            if !self.read.eat(b",")? {
                self.expect(b";")?;
                return Ok(made);
            }
            token = self.declarator()?;
        }
    }

    /// 1つの変数。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 1つの変数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Head, Token) -> Result<Option<usize>, Halt>)]
    fn variable_of(&mut self, head: &Head, token: Token) -> Result<Option<usize>, Halt> {
        let name = self.read.text(&token).to_vec();
        let local = self.within.is_some();
        let shape = self.dimensions(head.kind.clone())?;
        let shaped = span(token.place, self.read.last);
        let marks = self.marks()?;
        if local && marks.place.is_some() {
            self.wrong(span(token.place, self.read.last), "X3043", &[b"'", &name, b"': local variables cannot have semantics"]);
        }
        if self.annotations()? && local {
            self.wrong(span(token.place, self.read.last), "X3040", &[b"'", &name, b"': local variables cannot have annotations"]);
        }
        let mut usage = head.usage;
        if !local && !usage.has(Word::Static) && !usage.has(Word::Group) {
            usage = usage.with(Word::Uniform);
        }
        let writable = shape.kind.as_array().is_some() && shape.kind.innermost().as_object().is_some_and(|own| own.class.writable());
        let mut kind = Type { uniform: !local && usage.has(Word::Uniform) && !writable, ..shape.kind.clone() };
        let early = (local && self.read.at(b"=")?).then(|| {
            self.keep(Variable {
                name: name.clone(),
                kind: kind.clone(),
                usage,
                home: Home::Local,
                initial: None,
                semantic: None,
                register: None,
                offset: None,
                place: token.place,
            })
        });
        let hidden = early.map(|number| self.scopes.swap(&name, Some(Symbol::Variable(number))));
        let found = self.initial(&name, &mut kind, token.place, &shape);
        if let Some(hidden) = hidden {
            self.scopes.swap(&name, hidden);
        }
        let (initial, halt) = match found {
            Ok(initial) => (initial, None),
            Err(halt) => (None, Some(halt)),
        };
        if !local && name.windows(2).any(|pair| pair == b"::") {
            self.given_outside(&name, &kind, initial, token.place);
            return halt.map(Err).absent(Absent::Omitted, Ok(None));
        }
        if !self.fits_place(&name, head, &kind, token.place) || !self.fresh(&name, token.place) {
            return Ok(None);
        }
        if let Some(own) = marks.registers.first()
            && shape.kind.innermost().as_object().is_some_and(|object| object.class.reads())
            && !matches!(own.letter, b't' | b's')
        {
            self.wrong(own.place, "X3530", &[b"texture requires a 't' or 's' register"]);
        }
        if let Some(own) = marks.registers.first()
            && shape.kind.innermost().as_object().is_some_and(|object| object.class.samples())
            && !matches!(own.letter, b't' | b's')
        {
            self.wrong(own.place, "X3530", &[b"sampler requires an 's' or 't' register"]);
        }
        if let (Some(own), Some(other), false) = (marks.registers.first(), marks.registers.get(1), local)
            && own.profile == other.profile
            && own.letter == other.letter
        {
            let text = format!("Conflicting register semantics: '{own}' and '{other}'");
            self.wrong(span(token.place, self.read.last), "X3115", &[text.as_bytes()]);
        }
        if self.block.is_some() && kind.innermost().as_struct().is_some_and(|own| own.word == "interface") {
            self.wrong(token.place, "X3132", &[b"'", &name, b"': interfaces cannot be declared in buffers"]);
        }
        let open = kind.as_array().is_some_and(|(_, count)| count == 0);
        if open && initial.is_none() && halt.is_none() {
            self.wrong(shaped, "X3074", &[b"'", &name, b"': implicit array missing initial value"]);
        }
        if local && head.usage.has(Word::Const) && initial.is_none() && halt.is_none() && !self.failed {
            self.wrong(token.place, "X3012", &[b"'", &name, b"': missing initial value"]);
        }
        let offset = marks.offset.clone().map(|own| self.packed(&own, &kind));
        let home = if local { Home::Local } else { Home::Global(self.block) };
        let full = if local { name } else { self.qualified(&name) };
        if kind.innermost().as_object().is_some() {
            let mut all = Vec::new();
            for own in &marks.registers {
                if own.letter == b's' && self.applies(own) {
                    all.push(own.to_string());
                }
            }
            if all.len() > 1 {
                self.program.doubled.push((token.place, all.join("; ")));
            }
        }
        let made = Variable {
            name: full.clone(),
            register: self.bound(&marks, &kind),
            kind,
            usage,
            home,
            initial: initial.map(Rc::new),
            semantic: marks.semantic.clone(),
            offset,
            place: token.place,
        };
        let number = match early.and_then(|number| Some((number, self.program.variables.get_mut(number)?))) {
            Some((number, slot)) => {
                *slot = made;
                number
            }
            None => self.keep(made),
        };
        self.scopes.put(full, Symbol::Variable(number));
        halt.map(Err).absent(Absent::Omitted, Ok(Some(number)))
    }

    /// 今の名前空間での名前。
    ///
    /// # 契約
    /// - 後: 今の名前空間での名前 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Vec<u8>)]
    pub(super) fn qualified(&self, name: &[u8]) -> Vec<u8> {
        [self.prefix.as_slice(), name].concat()
    }

    /// 変数を足し、その番号を返す。
    ///
    /// # 契約
    /// - 後: 変数を足し、その番号を返す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Variable) -> usize)]
    pub(super) fn keep(&mut self, variable: Variable) -> usize {
        self.program.variables.push(variable);
        self.program.variables.len().saturating_sub(1)
    }

    /// `packoffset` の成分が型 `kind` に合うかを確かめ、4 バイトの単位の位置を返す。
    ///
    /// # 契約
    /// - 後: `packoffset` の成分が型 `kind` に合うかを確かめ、4 バイトの単位の位置を返す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Offset, &Type) -> u32)]
    pub(super) fn packed(&mut self, own: &Offset, kind: &Type) -> u32 {
        let fits = own.part.is_some_and(|part| {
            let count = kind.as_number().and_then(|number| match number.shape {
                Shape::One => Some(1),
                Shape::Vector(count) => Some(u32::from(count)),
                Shape::Matrix(..) => None,
            });
            count.map(|count| part.saturating_add(count) <= 4).absent(Absent::Omitted, part == 0)
        });
        if !fits {
            let text = format!("register or offset bind {} not valid", String::from_utf8_lossy(&own.text));
            self.homeless(own.place, "X3530", text);
        }
        own.number.saturating_mul(4).saturating_add(own.part.absent(Absent::Omitted, 0))
    }

    /// 場所に合わない指定と型を確かめる。
    ///
    /// # 契約
    /// - 後: 場所に合わない指定と型を確かめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8], &Head, &Type, Place) -> bool)]
    fn fits_place(&mut self, name: &[u8], head: &Head, kind: &Type, place: Place) -> bool {
        let usage = head.usage;
        let quoted = [b"'", name, b"': "].concat();
        if self.within.is_some() {
            for (word, code, text) in [(Word::Uniform, "X3047", "uniform"), (Word::Extern, "X3006", "extern")] {
                if usage.has(word) {
                    self.wrong(place, code, &[&quoted, format!("local variables cannot be declared '{text}'").as_bytes()]);
                    return false;
                }
            }
            return true;
        }
        for (word, text) in [(Word::Uniform, "uniform"), (Word::Extern, "extern")] {
            if usage.has(Word::Static) && usage.has(word) {
                self.wrong(place, "X3007", &[&quoted, format!("{text} global variables cannot be declared 'static'").as_bytes()]);
                return false;
            }
        }
        for (word, code, text) in [(Word::Volatile, "X3008", "volatile"), (Word::Inline, "X3055", "inline")] {
            if usage.has(word) {
                self.wrong(place, code, &[&quoted, format!("global variables cannot be declared '{text}'").as_bytes()]);
                return false;
            }
        }
        let inner = kind.innermost().clone();
        let fixed = matches!(inner.kind, Kind::Text)
            || inner.as_object().is_some_and(|object| {
                object.class.effect()
                    || object.class.stream()
                    || matches!(object.class, crate::kinds::Class::Blend | crate::kinds::Class::Depth)
                    || matches!(object.class, crate::kinds::Class::Raster | crate::kinds::Class::StateBlock)
            });
        if usage.has(Word::Static) && fixed {
            let text = format!("variables of type '{inner}' cannot be declared 'static'");
            self.wrong(place, "X3007", &[&quoted, text.as_bytes()]);
            return false;
        }
        if usage.has(Word::Static) {
            return true;
        }
        if inner.as_object().is_some_and(|object| object.class.stream()) {
            self.later(place, "X3514", format!("stream object '{}' cannot be declared in the global scope", String::from_utf8_lossy(name)));
        }
        if inner.as_number().is_some_and(|number| number.scalar == Scalar::Half) {
            let text = "To treat this variable as a float, use the backwards compatibility flag.";
            let name = String::from_utf8_lossy(name);
            let text = format!("'{name}': global variables cannot use the 'half' type in {}. {text}", self.profile);
            self.later(place, "X3650", text);
        }
        true
    }

    /// 名前の後ろの `: 意味` を全部読む。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 名前の後ろの `: 意味` を全部読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<Marks, Halt>)]
    pub(super) fn marks(&mut self) -> Result<Marks, Halt> {
        let mut marks = Marks::default();
        while self.read.at(b":")? {
            let colon = self.read.read_on()?.place;
            let token = self.read.glance(0)?;
            let text = self.read.text(&token).to_vec();
            match text.as_slice() {
                b"register" => self.register(&mut marks)?,
                b"packoffset" => self.offset(colon, &mut marks)?,
                _ => {
                    self.declarator()?;
                    marks.semantic = Some(Semantic::read(text, span(colon, self.read.last)).ok_or(Halt::Cut(Cut::Refused(Refusal::LargeNumber)))?);
                }
            }
            marks.place = Some(span(marks.place.absent(Absent::Omitted, colon), self.read.last));
        }
        Ok(marks)
    }

    /// `= 値` か `{ 状態 }`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 書かれた初めの値を、変数の型に変えたもの。型の並びの長さが書かれていなければ、値の数で決める @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self, kind
    /// - 失敗: 変えうる self, kind — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8], &mut Type, Place, &Shaped) -> Result<Option<Initial>, Halt>)]
    fn initial(&mut self, name: &[u8], kind: &mut Type, from: Place, shape: &Shaped) -> Result<Option<Initial>, Halt> {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8], &Type, Option<&Expr>, Place) -> ())]
    fn literal(&mut self, name: &[u8], kind: &Type, value: Option<&Expr>, place: Place) {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Type, Place) -> ())]
    fn fixed(&mut self, kind: &Type, place: Place) {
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
    /// - 変える: self, kind
    /// - 失敗: 変えうる self, kind — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8], &mut Type, Place, Place) -> Result<Option<Initial>, Halt>)]
    fn listed(&mut self, name: &[u8], kind: &mut Type, from: Place, open: Place) -> Result<Option<Initial>, Halt> {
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<Pieces>, Halt>)]
    fn list(&mut self) -> Result<Option<Pieces>, Halt> {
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
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Type) -> usize)]
    pub(super) fn units(kind: &Type) -> usize {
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<bool, Halt>)]
    pub(super) fn annotations(&mut self) -> Result<bool, Halt> {
        if !self.read.eat(b"<")? {
            return Ok(false);
        }
        while !self.read.eat(b">")? {
            let (_, kind) = self.specifier(super::usage::Spot::Global)?;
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

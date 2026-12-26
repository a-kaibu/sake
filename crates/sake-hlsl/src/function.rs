//! 関数の宣言。

use std::rc::Rc;

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::{Kind as Lexeme, Place, Token};
use crate::declare::Head;
use crate::expression::Start;
use crate::kinds::{Kind, Semantic, Type};
use crate::reader::{Halt, ending, span};
use crate::scope::Symbol;
use crate::tree::{Attribute, Function, Home, Initial, Variable};
use crate::usage::{Spot, Word};
use crate::{Compiler, words};

impl Compiler {
    /// 頭 `head` と名前 `token` の後ろの、引数の並びから終わりまで。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 頭 `head` と名前 `token` の後ろの、引数の並びから終わりまで @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Head, Token, Vec<Attribute>) -> Result<(), Halt>)]
    pub(super) fn function(&mut self, head: &Head, token: Token, attributes: Vec<Attribute>) -> Result<(), Halt> {
        let name = self.read.text(&token).to_vec();
        if let Some(class) = self.split(&name) {
            return self.outside(class, head, token, attributes);
        }
        let full = self.qualified(&name);
        let (mut function, place) = self.heading(head, token, &name, full.clone())?;
        self.fits_function(&name, head, token);
        function.attributes = attributes;
        let bodied = self.read.at(b"{")?;
        function.bodied = bodied;
        let number = self.registered(&full, function, place, bodied);
        if self.read.eat(b";")? {
            self.scopes.close();
            return self.settle();
        }
        if !bodied {
            return Err(self.unexpected());
        }
        self.settle()?;
        self.braced(number)
    }

    /// 名前 `token` の後ろの、引数の並びと意味の名前。`name` は誤りの文に書く名前、`full` は関数の名前。答えは中身の無い関数と、引数の並びの終わりまでの位置。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 引数の範囲を開いたままにして、頭 `head` の型を答えにした関数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    // Flux の内部エラーでこの関数の中身は読めないので、署名だけを与える。
    #[flux_rs::trusted]
    #[flux_rs::spec(fn(&mut Self, &Head, Token, &[u8], Vec<u8>) -> Result<(Function, Place), Halt>)]
    pub(super) fn heading(&mut self, head: &Head, token: Token, name: &[u8], full: Vec<u8>) -> Result<(Function, Place), Halt> {
        self.expect(b"(")?;
        self.scopes.open();
        let parameters = self.guarded(|own| own.parameters(name))?.absent_default(Absent::Omitted);
        let place = span(token.place, self.read.last);
        let semantic = self.trailer()?;
        let closing = span(ending(token.place), semantic.as_ref().map(|own| own.place).absent(Absent::Omitted, place));
        let precise = head.usage.has(Word::Precise);
        let function = Function {
            name: full,
            result: head.kind.clone(),
            parameters,
            closing,
            semantic,
            body: None,
            bodied: false,
            attributes: Vec::new(),
            place: token.place,
            owner: None,
            fixed: false,
            precise,
            this: None,
        };
        Ok((function, place))
    }

    /// 関数 `number` の `{ 文 … }` を読む。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 文の並びが関数の中身になり、引数の範囲が閉じる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    // Flux の内部エラーでこの関数の中身は読めないので、署名だけを与える。
    #[flux_rs::trusted]
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<(), Halt>)]
    pub(super) fn braced(&mut self, number: usize) -> Result<(), Halt> {
        let outer = self.within.replace(number);
        let body = self.block()?;
        self.within = outer;
        self.scopes.close();
        self.settle()?;
        if let Some(own) = self.program.functions.get_mut(number) {
            own.body = Some(Rc::new(body));
        }
        Ok(())
    }

    /// 引数の並びの後ろの、意味の名前と注釈。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 引数の並びの後ろの、意味の名前と注釈 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<Semantic>, Halt>)]
    pub(super) fn trailer(&mut self) -> Result<Option<Semantic>, Halt> {
        let marks = self.marks()?;
        let place = marks.registers.first().map(|own| own.place).or(marks.place.filter(|_| marks.offset.is_some()));
        if let Some(place) = place {
            self.warn(place, "X3202", &[b"location semantics do not apply to functions"]);
        }
        self.annotations()?;
        Ok(marks.semantic)
    }

    /// 関数に付けられない指定を確かめる。
    ///
    /// # 契約
    /// - 後: 関数に付けられない指定を確かめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8], &Head, Token) -> ())]
    pub(super) fn fits_function(&mut self, name: &[u8], head: &Head, token: Token) {
        for (word, code, text) in [(Word::Uniform, "X3047", "uniform"), (Word::Extern, "X3006", "extern")] {
            if head.usage.has(word) {
                self.wrong(token.place, code, &[b"'", name, format!("': functions cannot be declared '{text}'").as_bytes()]);
            }
        }
        if head.kind.as_object().is_some_and(|object| object.class.effect()) || matches!(head.kind.kind, Kind::Text) {
            self.wrong(token.place, "X3038", &[b"'", name, b"': function return value cannot contain Effects objects"]);
        }
    }

    /// 関数を名前の表に置く。同じ引数の宣言があれば、それを使う。
    ///
    /// # 契約
    /// - 後: 関数を名前の表に置く。同じ引数の宣言があれば、それを使う @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8], Function, crate::Place, bool) -> usize)]
    fn registered(&mut self, name: &[u8], function: Function, place: crate::Place, bodied: bool) -> usize {
        let known = match self.scopes.global(name) {
            None => Vec::new(),
            Some(Symbol::Function(all)) => all.clone(),
            Some(Symbol::Variable(_)) => {
                self.wrong(place, "X3003", &[b"'", name, b"' already defined as a variable"]);
                return 0;
            }
            Some(Symbol::Type(_) | Symbol::Member | Symbol::Other) => {
                self.wrong(place, "X3003", &[b"redefinition of '", name, b"'"]);
                return 0;
            }
        };
        let number = self.placed(&known, function, place, bodied);
        if !known.contains(&number) {
            let all = known.into_iter().chain([number]).collect();
            self.scopes.put_global(name.to_vec(), Symbol::Function(all));
        }
        number
    }

    /// 関数を足し、その番号を返す。`known` に同じ引数の宣言があれば、それを使う。
    ///
    /// # 契約
    /// - 後: 関数を足し、その番号を返す。`known` に同じ引数の宣言があれば、それを使う @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    // Flux の内部エラーでこの関数の中身は読めないので、署名だけを与える。
    #[flux_rs::trusted]
    #[flux_rs::spec(fn(&mut Self, &[usize], Function, crate::Place, bool) -> usize)]
    pub(super) fn placed(&mut self, known: &[usize], function: Function, place: crate::Place, bodied: bool) -> usize {
        let name = function.name.clone();
        let same = known.iter().copied().find(|&number| {
            self.program.functions.get(number).is_some_and(|own| self.signature(&own.parameters) == self.signature(&function.parameters))
        });
        let Some(number) = same else {
            self.program.functions.push(function);
            return self.program.functions.len().saturating_sub(1);
        };
        let Some(own) = self.program.functions.get(number) else { return number };
        if bodied && own.bodied {
            self.wrong(place, "X3003", &[b"redefinition of '", &name, b"'"]);
        } else if own.result != function.result {
            self.wrong(place, "X3068", &[b"'", &name, b"': function return value differs from prototype"]);
        } else if let Some(own) = self.program.functions.get_mut(number)
            && bodied
        {
            *own = function;
        }
        number
    }

    /// 重ねた関数を見分ける、引数の型と向き。
    ///
    /// # 契約
    /// - 後: 重ねた関数を見分ける、引数の型と向き @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &[usize]) -> Vec<(Type, bool)>)]
    pub(super) fn signature(&self, parameters: &[usize]) -> Vec<(Type, bool)> {
        let own = |&number: &usize| self.program.variables.get(number).map(|one| (one.kind.clone(), one.usage.has(Word::Out)));
        parameters.iter().filter_map(own).collect()
    }

    /// 引数の並び。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 引数の並び @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<Vec<usize>, Halt>)]
    pub(super) fn parameters(&mut self, function: &[u8]) -> Result<Vec<usize>, Halt> {
        let mut all = Vec::new();
        if self.read.at(b")")? {
            return Ok(all);
        }
        let next = self.read.glance(1)?;
        if self.read.at(b"void")? && self.read.text(&next) == b")" {
            self.read.read_on()?;
            return Ok(all);
        }
        let mut given = false;
        loop {
            self.ready_type(Spot::Parameter)?;
            let (usage, kind) = self.specifier(Spot::Parameter)?;
            let token = self.declarator()?;
            let name = self.read.text(&token).to_vec();
            let shape = self.dimensions(kind)?;
            let shaped = span(token.place, self.read.last);
            let marks = self.marks()?;
            self.annotations()?;
            let mut initial = None;
            if self.read.at(b"{")? {
                self.settings()?;
            }
            if self.read.eat(b"=")? {
                initial = self.assignment(Start::Tight)?;
                if usage.touches(Word::Out) {
                    let place = span(token.place, self.read.last);
                    self.wrong(place, "X3113", &[b"'", &name, b"': out parameters cannot have default values"]);
                }
                given = true;
            } else if given {
                self.wrong(token.place, "X3044", &[b"'", function, b"': missing default value for parameter '", &name, b"'"]);
            }
            self.fits_parameter(&name, usage, &shape.kind, token.place, shaped);
            let full = self.fresh(&name, token.place);
            let kind = Type { uniform: usage.has(Word::Uniform), ..shape.kind };
            let initial = initial.and_then(|value| self.implicit(value, &kind, shaped, None));
            let number = self.keep(Variable {
                name: name.clone(),
                register: self.bound(&marks, &kind),
                kind,
                usage: if usage.touches(Word::Out) { usage } else { usage.with(Word::In) },
                home: Home::Parameter,
                initial: initial.map(|value| Rc::new(Initial::One(value))),
                semantic: marks.semantic,
                offset: None,
                place: token.place,
            });
            if full {
                self.scopes.put(name, Symbol::Variable(number));
            }
            all.push(number);
            if !self.read.eat(b",")? {
                return Ok(all);
            }
        }
    }

    /// 引数に付けられない指定と型を確かめる。
    ///
    /// # 契約
    /// - 後: 引数に付けられない指定と型を確かめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8], crate::usage::Usage, &Type, crate::Place, crate::Place) -> ())]
    fn fits_parameter(&mut self, name: &[u8], usage: crate::usage::Usage, kind: &Type, place: crate::Place, shaped: crate::Place) {
        let quoted = [b"'", name, b"': "].concat();
        if matches!(kind.innermost().kind, Kind::Void) {
            self.wrong(place, "X3038", &[&quoted, b"function parameters cannot be void"]);
        }
        if kind.as_array().is_some_and(|(_, count)| count == 0) {
            self.wrong(shaped, "X3072", &[&quoted, b"array dimensions of function parameters must be explicit"]);
        }
        if usage.touches(Word::Out) && usage.has(Word::Uniform) {
            self.wrong(place, "X3062", &[&quoted, b"function parameters cannot be declared 'uniform out'"]);
        }
        if usage.touches(Word::Out) && usage.has(Word::Const) {
            self.wrong(place, "X3046", &[&quoted, b"output parameters cannot be declared 'const'"]);
        }
    }

    /// 次の字句が、場所 `spot` の宣言の頭になるか確かめる。知らない名前なら翻訳を終える。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 次の字句が、場所 `spot` の宣言の頭になるか確かめる。知らない名前なら翻訳を終える @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Spot) -> Result<(), Halt>)]
    pub(super) fn ready_type(&mut self, spot: Spot) -> Result<(), Halt> {
        let token = self.read.glance(0)?;
        let text = self.read.text(&token).to_vec();
        if Word::of(&text).is_some_and(|word| word.allowed(spot)) || self.type_ahead(0)? {
            return Ok(());
        }
        if token.kind == Lexeme::Word && !words::reserved(&text) {
            self.unrecognized(&token);
            return Err(Halt::End);
        }
        Err(self.unexpected())
    }
}

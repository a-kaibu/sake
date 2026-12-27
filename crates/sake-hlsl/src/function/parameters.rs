//! 関数の引数。
use super::*;

impl Compiler {
    /// 引数の並び。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 引数の並び @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<Vec<usize>, Halt>)]
    pub(crate) fn parameters(&mut self, function: &[u8]) -> Result<Vec<usize>, Halt> {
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
    #[flux_rs::spec(fn(&mut Self, &[u8], crate::usage::Usage, &Type, crate::Place, crate::Place) -> ())]
    pub(super) fn fits_parameter(&mut self, name: &[u8], usage: crate::usage::Usage, kind: &Type, place: crate::Place, shaped: crate::Place) {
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
}

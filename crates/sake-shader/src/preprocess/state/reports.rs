//! 知らせの文の作り方と、大きさの上限。

use super::*;

impl State {
    /// 名前 `name` のマクロの展開が、中身の名前をたどって同じ名前に戻るか。
    ///
    /// # 契約
    /// - 拒む: マクロが多すぎれば [`Stop::Refused`]
    /// - 後: 引数の名前も、`(` が続くかも区別せずにたどる @test(sake::guests d3dpreself::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — たどった分だけ残りの回数が減る
    #[flux_rs::spec(fn(&mut Self, Text) -> Result<bool, Stop>)]
    pub(in crate::preprocess) fn endless(&mut self, name: Text) -> Result<bool, Stop> {
        let mut path: Vec<(Vec<u8>, Rc<Macro>, usize)> = Vec::new();
        let mut done: BTreeSet<Vec<u8>> = BTreeSet::new();
        let mut next = Some(name);
        loop {
            self.spend()?;
            if let Some(key) = next.take().map(|name| self.sources.bytes(name)) {
                if path.iter().any(|(own, ..)| own == key) {
                    return Ok(true);
                }
                if let Some(target) = self.macros.body(key).filter(|_| !done.contains(key)) {
                    path.push((key.to_vec(), Rc::clone(target), 0));
                }
            }
            let Some((key, target, at)) = path.last_mut() else { return Ok(false) };
            if let Some(part) = target.body.get(*at) {
                *at = at.saturating_add(1);
                next = (part.token.kind == Kind::Word).then_some(part.token.text);
            } else {
                done.insert(core::mem::take(key));
                path.pop();
            }
        }
    }

    /// 位置 `place` の文 `text` を、種類 `class` の誤りとして足す。
    ///
    /// # 契約
    /// - 後: 名前 (ASCII でない字は `?`) と `(行,桁-終わりの桁)` と文の 1 行。終わりの桁は、同じ行で違う桁のときだけ書く。長すぎれば、決まった文に置き換える @test(sake::guests d3dpremix::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Place, &str, &[&[u8]]))]
    pub fn report(&mut self, place: Place, class: &str, text: &[&[u8]]) {
        let number = class.strip_prefix("warning ").filter(|_| self.warnings != Warnings::Plain);
        let raised = number.map(|number| format!("error {number}"));
        if raised.is_some() && core::mem::replace(&mut self.warnings, Warnings::Raised) == Warnings::Strict {
            self.report(place, "error X3129", &[b"warning treated as error"]);
        }
        let class = raised.as_deref().absent(Absent::Declined, class);
        self.wrong |= class.starts_with("error");
        let name = self.sources.named(place.name).iter().take(NAME_ROOM).map(|&byte| if byte.is_ascii() || self.naming == Naming::Whole { byte } else { b'?' });
        let mut line: Vec<u8> = name.collect();
        let end = if place.last_line == place.line && place.last != place.first { format!("-{}", place.last) } else { String::new() };
        line.extend_from_slice(format!("({},{}{end}): {class}", place.line, place.first).as_bytes());
        if !text.is_empty() {
            line.extend_from_slice(b": ");
        }
        for part in text {
            line.extend_from_slice(part);
        }
        line.push(b'\n');
        if line.len() < REPORT_ROOM {
            self.errors.extend(line);
        } else if class.starts_with("warning") {
            self.errors.extend_from_slice(b"Unable to create warning string");
        } else {
            self.errors.extend_from_slice(b"Error creating error string");
        }
    }

    /// 字句 `token` を、ここに来ないものとして誤りに足す。
    ///
    /// # 契約
    /// - 後: 種類ごとの X1500 の文。長い字句は途中で切る @test(sake::guests d3dpretok::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Token))]
    pub(in crate::preprocess) fn unexpected(&mut self, token: &Token) {
        let bytes = self.sources.bytes(token.text);
        let mut what = match token.kind {
            Kind::Word | Kind::Mark => [b"token '", bytes, b"'"].concat(),
            Kind::Quote => b"token '''".to_vec(),
            Kind::String => b"string constant".to_vec(),
            Kind::Integer => format!("integer '{}'", super::super::number::integer(&scan::value(bytes))).into_bytes(),
            Kind::Float => [b"float '", super::super::number::float(bytes).as_bytes(), b"'"].concat(),
            Kind::Newline => b"end of line".to_vec(),
            Kind::End => b"end of file".to_vec(),
        };
        what.truncate(TOKEN_ROOM);
        self.report(token.place, "error X1500", &[b"syntax error : unexpected ", &what]);
    }

    /// 字句の誤り `flaws` を文にする。
    ///
    /// # 契約
    /// - 後: 誤りごとの 1 行 @test(sake::guests d3dpretok::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Flaws))]
    fn flaws(&mut self, flaws: Flaws) {
        for (flaw, place) in flaws {
            let (class, text): (&str, &[u8]) = match flaw {
                Flaw::Comment => ("error X1001", b"comment continues past end of file"),
                Flaw::Hex => ("error X1002", b"hex value truncated to 64 bits"),
                Flaw::Octal => ("error X1003", b"octal value truncated to 64 bits"),
                Flaw::Decimal => ("error X1004", b"decimal value truncated to 64 bits"),
                Flaw::Line => ("error X1005", b"string continues past end of line"),
                Flaw::File => ("error X1006", b"string continues past end of file"),
                Flaw::Character => ("error X1007", b"character continues past end of file"),
            };
            self.report(place, class, &[text]);
        }
    }

    /// 今のソースの次の字句。指令もマクロも見ない。
    ///
    /// # 契約
    /// - 後: 字句の誤りは文にする @test(sake::guests d3dpretok::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Token)]
    pub fn plain(&mut self) -> Token {
        let mut flaws = Flaws::new();
        let token = self.included.last_mut().absent(Absent::Empty, &mut self.main).lexer.next(&self.sources, &mut flaws);
        self.flaws(flaws);
        self.budget = BUDGET;
        token
    }

    /// 取り込む名前か、`"` の名前を読む。
    ///
    /// # 契約
    /// - 拒む: 引用符で始まらなければ `None`
    /// - 後: [`Lexer::path`] の答え。字句の誤りは文にする @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, bool) -> Option<(Token, bool)>)]
    pub fn path(&mut self, angled: bool) -> Option<(Token, bool)> {
        let mut flaws = Flaws::new();
        let path = self.included.last_mut().absent(Absent::Empty, &mut self.main).lexer.path(&self.sources, &mut flaws, angled);
        self.flaws(flaws);
        path
    }

    /// 行の残りを、注釈も文字列も見ずに読み飛ばす。
    ///
    /// # 契約
    /// - 後: 次の字句は行の終わりかソースの終わり。読んだ文字を返す @test(sake::guests d3dpremix::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Vec<u8>)]
    pub fn drop_line(&mut self) -> Vec<u8> {
        self.included.last_mut().absent(Absent::Empty, &mut self.main).lexer.skip_line(&self.sources)
    }

    /// 文字 `bytes` を新しい置き場にして、全ての字句に切る。
    ///
    /// # 契約
    /// - 後: 字句の誤りは位置 `place` の文にする @test(sake::guests d3dpremac::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u8], Blame, Name) -> Cut)]
    pub(in crate::preprocess) fn cut(&mut self, bytes: &[u8], blame: Blame, name: Name) -> Cut {
        let source = self.sources.add(super::super::token::sealed(bytes));
        let (mut lexer, mut flaws, mut tokens) = (Lexer::new(source, name, blame), Flaws::new(), Vec::new());
        loop {
            let token = lexer.next(&self.sources, &mut flaws);
            if matches!(token.kind, Kind::End | Kind::Newline) {
                let flawed = !flaws.is_empty();
                self.flaws(flaws);
                return Cut { tokens, end: token.place, flawed };
            }
            tokens.push(token);
        }
    }

    /// 文字 `bytes` を新しい置き場にして、最初の字句だけを切る。
    ///
    /// # 契約
    /// - 後: 残りの文字は捨てる。最初の字句の誤りは位置 `place` の文にする @test(sake::guests d3dpremac::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u8], Place) -> Token)]
    pub fn first(&mut self, bytes: &[u8], place: Place) -> Token {
        let source = self.sources.add(super::super::token::sealed(bytes));
        let mut flaws = Flaws::new();
        let token = Lexer::new(source, place.name, Blame::Fixed(place)).next(&self.sources, &mut flaws);
        self.flaws(flaws);
        token
    }
}

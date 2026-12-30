//! マクロの指令 (#define・#undef)。

use super::*;

impl State {
    /// `#define`。
    ///
    /// # 契約
    /// - 拒む: 引数を集めているマクロの再定義なら [`Stop::Refused`]
    /// - 後: 引数の並びの誤りは 2 つまで文にし、マクロを作らない @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 中身を読んだ後に止まる
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    pub(super) fn define(&mut self) -> Result<(), Stop> {
        let Some(name) = self.named() else { return Ok(()) };
        let touches = self.lexer_touches();
        let parameters = if touches {
            match self.parameters() {
                Ok(parameters) => Some(parameters),
                Err(offender) => {
                    self.broken(offender);
                    return Ok(());
                }
            }
        } else {
            None
        };
        let mut body = Vec::new();
        let end = loop {
            let token = self.plain();
            if token.ends() {
                break token;
            }
            let word = (token.kind == Kind::Word).then(|| self.sources.bytes(token.text));
            let parameter = parameters.as_ref().and_then(|list| list.iter().position(|own| Some(self.sources.bytes(own.text)) == word));
            body.push(Part { token, parameter });
        };
        let key = self.sources.bytes(name.text).to_vec();
        self.insert(key, Macro { parameters: parameters.map(|list| list.len()), body }, end.place)?;
        self.queue.push_back(end.newline());
        Ok(())
    }

    /// 次の文字が `(` か。
    fn lexer_touches(&self) -> bool {
        self.file().lexer.touches(&self.sources)
    }

    /// 引数の並びの誤り `offender` を文にする。
    ///
    /// # 契約
    /// - 後: 行の終わりでなければ、次の字句も誤りにする @test(sake::guests d3dpremac::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Token))]
    fn broken(&mut self, offender: Token) {
        self.unexpected(&offender);
        if offender.ends() {
            self.queue.push_back(offender.newline());
            return;
        }
        let next = self.plain();
        if next.ends() {
            self.queue.push_back(next);
        } else {
            self.unexpected(&next);
            self.drop_line();
        }
    }

    /// マクロの引数の並び。
    ///
    /// # 契約
    /// - 拒む: 名前と `,` の並びでなければ、合わない字句
    /// - 後: 同じ名前は誤りの文を足して残す @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 合わない字句までを読む
    #[flux_rs::spec(fn(&mut Self) -> Result<Vec<Token>, Token>)]
    fn parameters(&mut self) -> Result<Vec<Token>, Token> {
        let mut list: Vec<Token> = Vec::new();
        self.plain();
        loop {
            let name = self.plain();
            if name.kind != Kind::Word {
                return Err(name);
            }
            let text = self.sources.bytes(name.text).to_vec();
            if list.iter().any(|own| self.sources.bytes(own.text) == text) {
                self.report(name.place, "error X1511", &[b"duplicate macro parameter '", &text, b"'"]);
            }
            list.push(name);
            let mark = self.plain();
            if self.sources.is(&mark, b")") {
                return Ok(list);
            }
            if !self.sources.is(&mark, b",") {
                return Err(mark);
            }
        }
    }

    /// 名前 `name` のマクロを表に入れる。違う中身を置き換えれば、位置 `end` の警告にする。
    ///
    /// # 契約
    /// - 拒む: 引数を集めているマクロなら [`Stop::Refused`]
    /// - 後: 名前のマクロは `new` @test(sake::guests d3dpremac::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Vec<u8>, Macro, Place) -> Result<(), Stop>)]
    pub(in crate::preprocess) fn insert(&mut self, name: Vec<u8>, new: Macro, end: Place) -> Result<(), Stop> {
        self.idle(&name)?;
        if self.macros.body(&name).is_some_and(|old| !self.same(old, &new)) {
            self.report(end, "warning X1519", &[b"'", &name, b"' : macro redefinition"]);
        }
        self.macros.define(name, new);
        Ok(())
    }

    /// 名前 `name` のマクロが、引数を集めている途中でないこと。
    fn idle(&self, name: &[u8]) -> Result<(), Stop> {
        if self.calling.iter().any(|&text| self.sources.bytes(text) == name) {
            return Err(Stop::Refused(Refusal::RedefinedCall));
        }
        Ok(())
    }

    /// マクロ `old` と `new` が同じか。
    ///
    /// # 契約
    /// - 後: 引数の数と、中身の字句の文字 (引数は番号) が同じなら真。間の空白は見ない @test(sake::guests d3dpremac::the_default_host_matches_windows)
    fn same(&self, old: &Macro, new: &Macro) -> bool {
        old.parameters == new.parameters
            && old.body.len() == new.body.len()
            && old.body.iter().zip(&new.body).all(|(old, new)| match (old.parameter, new.parameter) {
                (None, None) => self.sources.bytes(old.token.text) == self.sources.bytes(new.token.text),
                (old, new) => old == new,
            })
    }

    /// `#undef`。
    ///
    /// # 契約
    /// - 拒む: 引数を集めているマクロなら [`Stop::Refused`]
    /// - 後: 名前のマクロは無い @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 名前を読んだ後に止まる
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    pub(super) fn undef(&mut self) -> Result<(), Stop> {
        let Some(name) = self.named() else { return Ok(()) };
        let key = self.sources.bytes(name.text).to_vec();
        self.idle(&key)?;
        self.macros.forget(&key);
        let end = self.plain();
        self.settle(end);
        Ok(())
    }
}

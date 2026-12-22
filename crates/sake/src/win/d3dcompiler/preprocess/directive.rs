//! 前処理の指令 (`#` で始まる行) と、偽の枝の読み飛ばしと、ソースの終わり。

use super::super::cases::D3dcompilerCase;
use super::condition;
use super::lexer::{Blame, Lexer};
use super::scan;
use super::state::{File, Group, Macro, Part, Request, State, Stop};
use super::token::{Kind, Place, Token};

/// 取り込みを重ねられる数。32 個目は誤りになる。
const NESTED_FILES: usize = 31;
/// `#error` の文の長さの上限。
const ERROR_ROOM: usize = 255;
/// `#if` の式の中の引数が行をまたぎ、そこにまた `#if` があるときの、重なりの上限。
const NESTED_DIRECTIVES: u32 = 32;

impl Token {
    /// 行の終わりかソースの終わりか。
    ///
    /// # 契約
    /// - 後: 種類だけで決まる
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) const fn ends(&self) -> bool {
        matches!(self.kind, Kind::Newline | Kind::End)
    }

    /// 同じ位置の、行の終わりの字句。
    ///
    /// # 契約
    /// - 後: 種類だけを変える
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&Self) -> Self)]
    pub(super) const fn newline(&self) -> Self {
        Self { kind: Kind::Newline, ..*self }
    }
}

impl State {
    /// 次の字句。指令はここで済ませ、偽の枝は読み飛ばす。
    ///
    /// # 契約
    /// - 拒む: 取り込みが要れば [`Stop::Open`]、続けられなければ他の [`Stop`]
    /// - 後: 指令の行の終わりは残る。取り込んだソースの終わりは行の終わりになる @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 指令の途中で止まる
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self) -> Result<Token, Stop>)]
    pub(super) fn next(&mut self) -> Result<Token, Stop> {
        loop {
            self.spend()?;
            let token = match self.queue.pop_front() {
                Some(token) => token,
                None if self.skip.is_some() => {
                    self.skipped()?;
                    continue;
                }
                None => {
                    let token = self.plain();
                    if token.kind == Kind::End && self.aside != Some(self.calling.len()) {
                        self.unclosed(&token);
                    }
                    if self.fresh && self.sources.is(&token, b"#") {
                        self.nested = self.nested.saturating_add(1);
                        if self.nested > NESTED_DIRECTIVES {
                            return Err(Stop::Refused(D3dcompilerCase::DeepDirective));
                        }
                        self.hash = token.place;
                        self.directive()?;
                        self.nested = self.nested.saturating_sub(1);
                        continue;
                    }
                    token
                }
            };
            self.fresh |= token.ends();
            return Ok(if token.kind == Kind::End { self.finish(token) } else { token });
        }
    }

    /// 終わりの字句 `end` の所で、閉じていない `#if` を誤りにする。
    ///
    /// # 契約
    /// - 後: 取り込んだソースの組は取り除き、最初のソースの組は残す @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 変える: self.groups, self.errors
    ///
    /// 篩型で絞らない: 字句は終わりの字句
    #[flux_rs::spec(fn(&mut Self, &Token))]
    fn unclosed(&mut self, end: &Token) {
        let base = self.file().base;
        if self.groups.len() > base {
            self.report(end.place, "error X1502", &[b"unexpected end of file"]);
            if !self.included.is_empty() {
                self.groups.truncate(base);
            }
        }
    }

    /// 終わりの字句 `end` を渡す。取り込んだソースなら閉じる。
    ///
    /// # 契約
    /// - 後: 取り込んだソースでは行の終わりに変える @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 字句は終わりの字句
    #[flux_rs::spec(fn(&mut Self, Token) -> Token)]
    fn finish(&mut self, end: Token) -> Token {
        if self.included.is_empty() {
            return end;
        }
        self.unclosed(&end);
        self.closed.extend(self.included.pop().and_then(|file| file.opened));
        end.newline()
    }

    /// 指令の行の終わりのはずの字句 `token` を確かめる。
    ///
    /// # 契約
    /// - 後: 行の終わりなら先に渡す字句に足す。他の字句なら誤りにして、行の残りを読み飛ばす @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 字句はどの値でも
    #[flux_rs::spec(fn(&mut Self, Token))]
    fn settle(&mut self, token: Token) {
        if token.ends() {
            self.queue.push_back(token);
        } else {
            self.refuse(token);
        }
    }

    /// 指令の途中に来た字句 `token` を誤りにして、行を終える。
    ///
    /// # 契約
    /// - 後: 行の終わりなら先に渡す字句に足し、他の字句なら行の残りを読み飛ばす @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 字句はどの値でも
    #[flux_rs::spec(fn(&mut Self, Token))]
    fn refuse(&mut self, token: Token) {
        self.unexpected(&token);
        if token.ends() {
            self.queue.push_back(token);
        } else {
            self.abandon();
        }
    }

    /// 行の残りを読み飛ばして、行を終える。
    ///
    /// # 契約
    /// - 後: 行の終わりかソースの終わりを、先に渡す字句に足す @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self))]
    fn abandon(&mut self) {
        self.drop_line();
        let end = self.plain();
        self.queue.push_back(end);
    }

    /// `#` の後ろの指令を済ませる。
    ///
    /// # 契約
    /// - 拒む: 続けられなければ [`Stop`]
    /// - 後: 知らない指令は X1504 にして行を読み飛ばす @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 指令の途中で止まる
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn directive(&mut self) -> Result<(), Stop> {
        self.fresh = false;
        let word = self.plain();
        if word.kind != Kind::Word {
            self.refuse(word);
            return Ok(());
        }
        match self.sources.bytes(word.text) {
            b"define" => self.define()?,
            b"undef" => self.undef()?,
            b"include" => self.include()?,
            b"error" => return self.fail(word.place),
            b"line" => self.renumber(),
            b"pragma" => super::pragma::read(self)?,
            b"if" => {
                let answer = condition::evaluate(self)?;
                if let Some(next) = answer.next {
                    self.settle(next);
                }
                self.group(answer.value);
            }
            b"ifdef" => self.known(true)?,
            b"ifndef" => self.known(false)?,
            b"elif" => self.elif()?,
            b"else" => self.otherwise(word.place),
            b"endif" => {
                if self.grouped() {
                    self.groups.pop();
                } else {
                    self.report(word.place, "error X1510", &[b"unexpected #endif"]);
                }
                let end = self.plain();
                self.settle(end);
            }
            other => {
                let name = other.to_vec();
                self.report(word.place, "error X1504", &[b"invalid preprocessor command '", &name, b"'"]);
                self.abandon();
            }
        }
        Ok(())
    }

    /// 指令の後ろの、マクロの名前。
    ///
    /// # 契約
    /// - 拒む: 名前でないか `defined` なら、誤りにして `None`
    /// - 後: 読んだ名前 @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self) -> Option<Token>)]
    fn named(&mut self) -> Option<Token> {
        let name = self.plain();
        if name.kind == Kind::Word && self.sources.bytes(name.text) != b"defined" {
            return Some(name);
        }
        self.refuse(name);
        None
    }

    /// 条件の値 `value` の組を始める。
    ///
    /// # 契約
    /// - 後: 値が無ければ (式の誤り) 組を作らない。偽なら読み飛ばし始める @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 変える: self.groups, self.skip, self.queue
    ///
    /// 篩型で絞らない: 値はどれでも
    #[flux_rs::spec(fn(&mut Self, Option<bool>))]
    fn group(&mut self, value: Option<bool>) {
        if let Some(taken) = value {
            self.groups.push(Group { taken, last: false });
            if !taken {
                self.start_skip();
            }
        }
    }

    /// 偽の枝を読み飛ばし始める。
    ///
    /// # 契約
    /// - 後: 指令の行の終わりは渡さない @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 変える: self.skip, self.queue
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self))]
    fn start_skip(&mut self) {
        self.skip = Some(0);
        self.queue.clear();
    }

    /// `#ifdef` と `#ifndef`。マクロがあるときに真かを `wanted` で渡す。
    ///
    /// # 契約
    /// - 拒む: マクロが多すぎれば [`Stop::Refused`]
    /// - 後: 名前でなければ組を作らない。後ろの余計な字句は誤りにするが、値は使う @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 名前までを読む
    ///
    /// 篩型で絞らない: 真偽のどちらでも
    #[flux_rs::spec(fn(&mut Self, bool) -> Result<(), Stop>)]
    fn known(&mut self, wanted: bool) -> Result<(), Stop> {
        let Some(name) = self.named() else { return Ok(()) };
        let known = self.defined(name.text)?;
        let end = self.plain();
        self.settle(end);
        self.group(Some(known == wanted));
        Ok(())
    }

    /// 真の枝を読んでいるときの `#elif`。
    ///
    /// # 契約
    /// - 拒む: 式が続けられなければ [`Stop`]
    /// - 後: 式を調べてから組を見る。式の誤りなら読み続ける @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 式の途中で止まる
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn elif(&mut self) -> Result<(), Stop> {
        let answer = condition::evaluate(self)?;
        let Some(next) = answer.next else { return Ok(()) };
        let mut skip = false;
        if answer.value.is_some() {
            let base = self.file().base;
            match self.groups.last().copied() {
                Some(group) if self.groups.len() > base => {
                    skip = !group.last;
                    if group.last {
                        self.report(next.place, "error X1513", &[b"unexpected #elif following #else"]);
                    }
                }
                _ => self.report(next.place, "error X1508", &[b"unexpected #elif"]),
            }
        }
        self.settle(next);
        if skip {
            self.start_skip();
        }
        Ok(())
    }

    /// 真の枝を読んでいるときの、位置 `word` の `#else`。
    ///
    /// # 契約
    /// - 後: 組が無いか 2 つ目なら誤りにして読み続ける @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self, Place))]
    fn otherwise(&mut self, word: Place) {
        let base = self.file().base;
        let open = self.groups.len() > base;
        let skip = match self.groups.last_mut() {
            Some(group) if open => !core::mem::replace(&mut group.last, true),
            _ => false,
        };
        if !open {
            self.report(word, "error X1509", &[b"unexpected #else"]);
        } else if !skip {
            self.report(word, "error X1514", &[b"unexpected #else following #else"]);
        }
        let end = self.plain();
        self.settle(end);
        if skip {
            self.start_skip();
        }
    }

    /// 偽の枝を、真の枝が始まるか終わりに着くまで読み飛ばす。
    ///
    /// # 契約
    /// - 拒む: `#elif` の式が続けられなければ [`Stop`]
    /// - 後: 行ごとに字句に切り、`#` で始まる行だけを見る @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 式の途中で止まる
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn skipped(&mut self) -> Result<(), Stop> {
        let mut start = true;
        while let Some(depth) = self.skip {
            self.spend()?;
            let token = self.plain();
            if token.kind == Kind::End {
                self.unclosed(&token);
                self.queue.push_back(token);
                return Ok(());
            }
            let hash = core::mem::replace(&mut start, token.ends()) && self.sources.is(&token, b"#");
            if !hash {
                continue;
            }
            self.hash = token.place;
            let word = self.plain();
            if word.ends() {
                start = true;
                if word.kind == Kind::End {
                    self.queue.push_back(word);
                    return Ok(());
                }
                continue;
            }
            match (self.sources.bytes(word.text), depth.checked_sub(1)) {
                (b"if" | b"ifdef" | b"ifndef", _) => self.skip = Some(depth.saturating_add(1)),
                (b"endif", Some(outer)) => self.skip = Some(outer),
                (b"endif", None) if !self.grouped() => {
                    self.report(word.place, "error X1510", &[b"unexpected #endif"]);
                    self.drop_line();
                }
                (b"endif", None) => {
                    self.groups.pop();
                    self.resume();
                    return Ok(());
                }
                (b"else", None) => self.skipped_else(word.place),
                (b"elif", None) => start = self.skipped_elif(word.place)?,
                _ => {
                    self.drop_line();
                }
            }
        }
        Ok(())
    }

    /// 読み飛ばしを終える。
    ///
    /// # 契約
    /// - 後: 指令の後ろの字句は誤りにせず読み飛ばし、行の終わりは渡す @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self))]
    fn resume(&mut self) {
        self.skip = None;
        let end = self.plain();
        if end.ends() {
            self.queue.push_back(end);
        } else {
            self.abandon();
        }
    }

    /// 今読んでいるソースで始めた条件の組が残っているか。
    ///
    /// # 契約
    /// - 後: 取り込んだソースの外の組は数えない
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&Self) -> bool)]
    fn grouped(&self) -> bool {
        self.groups.len() > self.file().base
    }

    /// 偽の枝を読み飛ばしているときの、位置 `word` の `#else`。
    ///
    /// # 契約
    /// - 後: 今までに真の枝が無ければ読み始める。組が無いか 2 つ目なら誤りにして読み飛ばし続ける @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self, Place))]
    fn skipped_else(&mut self, word: Place) {
        let open = self.grouped();
        let Some(group) = self.groups.last_mut().filter(|_| open) else {
            return self.report(word, "error X1509", &[b"unexpected #else"]);
        };
        if core::mem::replace(&mut group.last, true) {
            self.report(word, "error X1514", &[b"unexpected #else following #else"]);
        } else if !core::mem::replace(&mut group.taken, true) {
            self.resume();
        }
    }

    /// 偽の枝を読み飛ばしているときの、位置 `word` の `#elif`。
    ///
    /// # 契約
    /// - 拒む: 式が続けられなければ [`Stop`]
    /// - 後: 今までに真の枝が無いときだけ式を調べ、真なら読み始める。組が無ければ式の後ろで誤りにして読み飛ばし続ける。答えは、行を終わりまで読んだか @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 式の途中で止まる
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self, Place) -> Result<bool, Stop>)]
    fn skipped_elif(&mut self, word: Place) -> Result<bool, Stop> {
        let group = self.groups.last().copied().filter(|_| self.grouped());
        if group.is_some_and(|group| group.last) {
            self.report(word, "error X1513", &[b"unexpected #elif following #else"]);
        } else if group.is_none_or(|group| !group.taken) {
            self.skip = None;
            let answer = condition::evaluate(self)?;
            if let Some(next) = answer.next {
                if group.is_none() && answer.value.is_some() {
                    self.report(next.place, "error X1508", &[b"unexpected #elif"]);
                }
                self.settle(next);
            }
            if group.is_some() && answer.value == Some(true) {
                if let Some(group) = self.groups.last_mut() {
                    group.taken = true;
                }
            } else {
                self.start_skip();
            }
            return Ok(true);
        }
        Ok(false)
    }

    /// `#define`。
    ///
    /// # 契約
    /// - 拒む: 引数を集めているマクロの再定義なら [`Stop::Refused`]
    /// - 後: 引数の並びの誤りは 2 つまで文にし、マクロを作らない @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 中身を読んだ後に止まる
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn define(&mut self) -> Result<(), Stop> {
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
    ///
    /// # 契約
    /// - 後: 間に空白があれば偽
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&Self) -> bool)]
    fn lexer_touches(&self) -> bool {
        self.file().lexer.touches(&self.sources)
    }

    /// 引数の並びの誤り `offender` を文にする。
    ///
    /// # 契約
    /// - 後: 行の終わりでなければ、次の字句も誤りにする @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 字句はどの値でも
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 合わない字句までを読む
    ///
    /// 篩型で絞らない: 引数が無い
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
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 名前も中身もどの値でも
    #[flux_rs::spec(fn(&mut Self, Vec<u8>, Macro, Place) -> Result<(), Stop>)]
    pub(super) fn insert(&mut self, name: Vec<u8>, new: Macro, end: Place) -> Result<(), Stop> {
        self.idle(&name)?;
        if self.macros.body(&name).is_some_and(|old| !self.same(old, &new)) {
            self.report(end, "warning X1519", &[b"'", &name, b"' : macro redefinition"]);
        }
        self.macros.define(name, new);
        Ok(())
    }

    /// 名前 `name` のマクロが、引数を集めている途中でないこと。
    ///
    /// # 契約
    /// - 拒む: 集めている途中なら [`Stop::Refused`]
    /// - 後: 呼び出しの中に無い
    ///
    /// 篩型で絞らない: 名前はどの値でも
    #[flux_rs::spec(fn(&Self, &[u8]) -> Result<(), Stop>)]
    fn idle(&self, name: &[u8]) -> Result<(), Stop> {
        if self.calling.iter().any(|&text| self.sources.bytes(text) == name) {
            return Err(Stop::Refused(D3dcompilerCase::RedefinedCall));
        }
        Ok(())
    }

    /// マクロ `old` と `new` が同じか。
    ///
    /// # 契約
    /// - 後: 引数の数と、中身の字句の文字 (引数は番号) が同じなら真。間の空白は見ない @test(sake::guests d3dpremac::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&Self, &Macro, &Macro) -> bool)]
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 名前を読んだ後に止まる
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn undef(&mut self) -> Result<(), Stop> {
        let Some(name) = self.named() else { return Ok(()) };
        let key = self.sources.bytes(name.text).to_vec();
        self.idle(&key)?;
        self.macros.forget(&key);
        let end = self.plain();
        self.settle(end);
        Ok(())
    }

    /// `#include`。
    ///
    /// # 契約
    /// - 拒む: 中身がまだ無ければ [`Stop::Open`]、開けなければ [`Stop::Failed`]、マクロの引数の外の空のソースなら [`Stop::Invalid`]
    /// - 後: 行の終わりを渡してから、取り込んだソースを読む @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 名前を読んだ後に止まる
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn include(&mut self) -> Result<(), Stop> {
        let Some((path, system)) = self.path(true) else {
            let token = self.plain();
            self.unexpected(&token);
            if token.kind == Kind::End {
                self.queue.push_back(token);
                return Ok(());
            }
            let next = self.plain();
            if token.ends() || !next.ends() {
                self.refuse(next);
            } else {
                self.queue.push_back(next);
            }
            return Ok(());
        };
        let mut end = self.plain();
        let name = self.sources.bytes(path.text).to_vec();
        if !self.handler {
            let text = b"No include handler specified, can't perform a #include. Use D3DX APIs or provide your own include handler.";
            self.report(path.place, "error X1505", &[text]);
            return Err(Stop::Failed);
        }
        if self.included.len() >= NESTED_FILES {
            self.report(path.place, "error X1506", &[b"too many nested #includes"]);
            return Err(Stop::Failed);
        }
        let Some(given) = self.given.get(self.opened).cloned() else {
            return Err(Stop::Open(Request { name, system, parent: self.file().opened }));
        };
        let Some(text) = given else {
            self.report(path.place, "error X1507", &[b"failed to open source file: '", &name, b"'"]);
            return Err(Stop::Failed);
        };
        let source = self.sources.add(text);
        if self.sources.size(source) == 0 && self.calling.is_empty() {
            self.closed.push(self.opened);
            return Err(Stop::Invalid);
        }
        if !end.ends() {
            self.unexpected(&end);
            self.drop_line();
            end = self.plain();
        }
        self.queue.push_back(end.newline());
        let name = self.sources.name(&name);
        self.included.push(File { lexer: Lexer::new(source, name, Blame::Start), base: self.groups.len(), opened: Some(self.opened) });
        self.opened = self.opened.saturating_add(1);
        Ok(())
    }

    /// 位置 `place` の `#error`。
    ///
    /// # 契約
    /// - 拒む: 必ず [`Stop::Failed`]
    /// - 後: 行の残りを、先頭の空白を除いて文にする。長ければ途中で切る @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 文を足してから止まる
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self, Place) -> Result<(), Stop>)]
    fn fail(&mut self, place: Place) -> Result<(), Stop> {
        let rest = self.drop_line();
        let blanks = rest.iter().take_while(|byte| matches!(byte, b' ' | b'\t' | 11 | 12 | b'\r')).count();
        let text = rest.get(blanks..).unwrap_or_default();
        self.report(place, "error", &[text.get(..ERROR_ROOM).unwrap_or(text)]);
        Err(Stop::Failed)
    }

    /// `#line`。
    ///
    /// # 契約
    /// - 後: 次の行の番号と、あれば名前を変える @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self))]
    fn renumber(&mut self) {
        let number = self.plain();
        let value = if number.kind == Kind::Integer { u32::try_from(scan::value(self.sources.bytes(number.text)).value).ok() } else { None };
        let Some(value) = value else { return self.refuse(number) };
        if let Some((path, _)) = self.path(false) {
            let name = self.sources.bytes(path.text).to_vec();
            let name = self.sources.renamed(name);
            let lexer = self.lexer();
            lexer.renumber(value.wrapping_sub(1).wrapping_add(lexer.line.wrapping_sub(path.place.last_line)), Some(name));
            let end = self.plain();
            return self.settle(end);
        }
        let end = self.plain();
        let lexer = self.lexer();
        let passed = lexer.line.wrapping_sub(end.place.last_line);
        if end.ends() {
            lexer.line = value.wrapping_add(passed).wrapping_sub(if end.kind == Kind::End { 2 } else { 1 });
            return self.settle(end);
        }
        self.unexpected(&end);
        self.lexer().renumber(value.wrapping_add(passed).wrapping_sub(2), None);
        self.abandon();
    }
}

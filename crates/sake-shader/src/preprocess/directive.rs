//! 前処理の指令 (`#` で始まる行) と、偽の枝の読み飛ばしと、ソースの終わり。

use sake_num::{Absent, OrAbsent as _};

use crate::preprocess::Refusal;
use super::condition;
use super::lexer::{Blame, Lexer};
use super::scan;
use super::state::{File, Group, Macro, Part, Request, State, Stop};
use super::token::{Kind, Place, Token};
mod conditional;
mod define;
mod include;

/// 取り込みを重ねられる数。32 個目は誤りになる。
const NESTED_FILES: usize = 31;
/// `#error` の文の長さの上限。
const ERROR_ROOM: usize = 255;
/// `#if` の式の中の引数が行をまたぎ、そこにまた `#if` があるときの、重なりの上限。
const NESTED_DIRECTIVES: u32 = 32;

impl Token {
    /// 行の終わりかソースの終わりか。
    #[must_use]
    pub(super) const fn ends(&self) -> bool {
        matches!(self.kind, Kind::Newline | Kind::End)
    }

    /// 同じ位置の、行の終わりの字句。
    #[must_use]
    pub const fn newline(&self) -> Self {
        Self { kind: Kind::Newline, ..*self }
    }
}

impl State {
    /// 次の字句。指令はここで済ませ、偽の枝は読み飛ばす。
    ///
    /// # 契約
    /// - 拒む: 取り込みが要れば [`Stop::Open`]、続けられなければ他の [`Stop`]
    /// - 後: 指令の行の終わりは残る。取り込んだソースの終わりは行の終わりになる @test(sake::guests d3dpremix::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Result<Token, Stop>)]
    pub fn token(&mut self) -> Result<Token, Stop> {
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
                            return Err(Stop::Refused(Refusal::DeepDirective));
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
    #[flux_rs::spec(fn(&mut Self) -> Option<Token>)]
    fn named(&mut self) -> Option<Token> {
        let name = self.plain();
        if name.kind == Kind::Word && self.sources.bytes(name.text) != b"defined" {
            return Some(name);
        }
        self.refuse(name);
        None
    }

    /// 位置 `place` の `#error`。
    ///
    /// # 契約
    /// - 拒む: 必ず [`Stop::Failed`]
    /// - 後: 行の残りを、先頭の空白を除いて文にする。長ければ途中で切る @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 文を足してから止まる
    #[flux_rs::spec(fn(&mut Self, Place) -> Result<(), Stop>)]
    fn fail(&mut self, place: Place) -> Result<(), Stop> {
        let rest = self.drop_line();
        let blanks = rest.iter().take_while(|byte| matches!(byte, b' ' | b'\t' | 11 | 12 | b'\r')).count();
        let text = rest.get(blanks..).absent_default(Absent::PastEnd);
        self.report(place, "error", &[text.get(..ERROR_ROOM).absent(Absent::PastEnd, text)]);
        Err(Stop::Failed)
    }
}

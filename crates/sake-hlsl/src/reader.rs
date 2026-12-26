//! 前処理を通った字句を、先読みしながら渡す。

use std::collections::VecDeque;

use sake_num::{Absent, OrAbsent as _};
use crate::Refusal;
use sake_shader::preprocess::{Expander, Kind, Join, Place, State, Stop, Text, Token};

/// 読み続けられないわけ。
#[derive(Clone, Debug)]
pub(super) enum Halt {
    /// 文法の誤り。文はもう書いた。
    Syntax,
    /// 翻訳の終わり。
    End,
    /// 読むのを打ち切る。
    Cut(Cut),
}

/// 読むのを打ち切るわけ。
#[derive(Clone, Debug)]
pub(super) enum Cut {
    /// 前処理が止まった。
    Stop(Stop),
    /// 翻訳の答えが決まらない。
    Refused(Refusal),
}

impl From<Stop> for Halt {
    /// 前処理が止まった訳を、読むのを止めた訳にする。
    ///
    /// # 契約
    /// - 後: 前処理が止まった訳を、読むのを止めた訳にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Stop) -> Self)]
    fn from(stop: Stop) -> Self {
        Self::Cut(Cut::Stop(stop))
    }
}

/// 字句の読み手。
#[derive(Debug)]
pub(super) struct SourceReader {
    /// 前処理の状態。
    pub(super) state: State,
    expander: Expander,
    ahead: VecDeque<Token>,
    /// 意味の誤りの後、まだ渡せる字句の数。
    left: Option<usize>,
    /// 最後に取った字句の位置。
    pub(super) last: Place,
}

/// `from` の初めから `to` の終わりまで。
///
/// # 契約
/// - 後: `from` の初めから `to` の終わりまで @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Place, Place) -> Place)]
pub(super) const fn span(from: Place, to: Place) -> Place {
    Place { name: from.name, line: from.line, first: from.first, last_line: to.last_line, last: to.last }
}

/// `place` の最後の字の位置。
///
/// # 契約
/// - 後: `place` の最後の字の位置 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Place) -> Place)]
pub(super) const fn ending(place: Place) -> Place {
    Place { line: place.last_line, first: place.last, ..place }
}

impl SourceReader {
    /// `state` のソースを読む。
    ///
    /// # 契約
    /// - 後: `state` のソースを読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(State) -> Self)]
    pub(super) fn new(state: State) -> Self {
        let last = state.hash;
        Self { state, expander: Expander::default(), ahead: VecDeque::new(), left: None, last }
    }

    /// 次の字句を前処理から取る。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 行の終わりでない次の字句。`__FILE__` の値は文字列 @test(sake::guests d3dcompargs::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<Token, Halt>)]
    fn pull(&mut self) -> Result<Token, Halt> {
        loop {
            let mut token = self.expander.next(&mut self.state)?.token;
            // `__FILE__` の値は前処理では名前の字句、翻訳では文字列。
            if token.kind == Kind::Word && self.text(&token).starts_with(b"\"") {
                token.kind = Kind::String;
            }
            if token.kind != Kind::Newline {
                return Ok(token);
            }
        }
    }

    /// `at` 個先の字句。0 が次の字句。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `at` 個先の字句。0 が次の字句 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<Token, Halt>)]
    pub(super) fn glance(&mut self, at: usize) -> Result<Token, Halt> {
        if self.left.is_some_and(|left| left <= at) {
            let text = Text { source: 0, start: 0, end: 0 };
            return Ok(Token { kind: Kind::End, text, place: self.last, join: Join::Tight, bare: false });
        }
        while self.ahead.len() <= at {
            let token = self.pull()?;
            self.ahead.push_back(token);
        }
        self.ahead.get(at).copied().ok_or(Halt::End)
    }

    /// 次の字句を取る。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 次の字句を取る @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<Token, Halt>)]
    pub(super) fn read_on(&mut self) -> Result<Token, Halt> {
        let token = self.glance(0)?;
        self.ahead.pop_front();
        self.left = self.left.map(|left| left.saturating_sub(1));
        self.last = token.place;
        Ok(token)
    }

    /// 取っておいた字句 `tokens` を、次から渡す。
    ///
    /// # 契約
    /// - 後: 取っておいた字句 `tokens` を、次から渡す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Vec<Token>) -> ())]
    pub(super) fn replay(&mut self, tokens: Vec<Token>) {
        for token in tokens.into_iter().rev() {
            self.ahead.push_front(token);
        }
    }

    /// 後 `count` 個だけ渡し、そこを終わりとする。
    ///
    /// # 契約
    /// - 後: 後 `count` 個だけ渡し、そこを終わりとする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, usize) -> ())]
    pub(super) fn close(&mut self, count: usize) {
        self.left = Some(self.left.map(|left| left.min(count)).absent(Absent::Omitted, count));
    }

    /// 残りのソースを、前処理だけ終わりまで通す。
    ///
    /// # 契約
    /// - 拒む: 前処理が止まれば `Err`
    /// - 後: 残りの取り込みと、前処理の誤りと警告も済んでいる @test(sake::guests d3dcompargs::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 止まる所までに書いた誤りが残る
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Halt>)]
    pub(super) fn drain(&mut self) -> Result<(), Halt> {
        while !self.ahead.iter().any(|token| token.kind == Kind::End) {
            let token = self.pull()?;
            self.ahead.push_back(token);
        }
        Ok(())
    }

    /// 字句の文字。
    ///
    /// # 契約
    /// - 後: 字句の文字 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &Token) -> &[u8])]
    pub(super) fn text(&self, token: &Token) -> &[u8] {
        self.state.sources.bytes(token.text)
    }

    /// 次の字句が記号か語 `text` か。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 次の字句が記号か語 `text` か @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<bool, Halt>)]
    pub(super) fn at(&mut self, text: &[u8]) -> Result<bool, Halt> {
        let token = self.glance(0)?;
        Ok(matches!(token.kind, Kind::Mark | Kind::Word) && self.text(&token) == text)
    }

    /// 次の字句が `text` なら取る。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 次の字句が `text` なら取る @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<bool, Halt>)]
    pub(super) fn eat(&mut self, text: &[u8]) -> Result<bool, Halt> {
        let found = self.at(text)?;
        if found {
            self.read_on()?;
        }
        Ok(found)
    }

    /// 次の字句が思わぬものだと書く。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 次の字句が思わぬものだと書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<Halt, Halt>)]
    pub(super) fn unexpected(&mut self) -> Result<Halt, Halt> {
        let token = self.glance(0)?;
        let bytes = self.text(&token).to_vec();
        let what = match token.kind {
            Kind::Word | Kind::Mark | Kind::Newline => [b"token '", bytes.as_slice(), b"'"].concat(),
            Kind::Quote => b"token '''".to_vec(),
            Kind::String => b"string constant".to_vec(),
            Kind::Integer => b"integer constant".to_vec(),
            Kind::Float => b"float constant".to_vec(),
            Kind::End => b"end of file".to_vec(),
        };
        self.state.report(token.place, "error X3000", &[b"syntax error: unexpected ", &what]);
        Ok(Halt::Syntax)
    }

    /// `text` まで読み飛ばして取る。無ければ翻訳を終える。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `text` まで読み飛ばして取る。無ければ翻訳を終える @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<(), Halt>)]
    pub(super) fn skip(&mut self, text: &[u8]) -> Result<(), Halt> {
        loop {
            if self.at(text)? {
                self.read_on()?;
                return Ok(());
            }
            if self.glance(0)?.kind == Kind::End {
                return Err(Halt::End);
            }
            self.read_on()?;
        }
    }
}

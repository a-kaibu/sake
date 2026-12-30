//! マクロの展開。字句を 1 つずつ、展開を終えたものとして渡す。

use std::rc::Rc;

use sake_num::{Absent, OrAbsent as _};

use super::lexer::{Blame, Opening};
use super::state::{Macro, State, Stop};
use crate::preprocess::Refusal;
use super::token::{Join, Kind, Place, Token};
mod call;

/// 重ねて集められる引数の深さの上限。Windows は 10000 では落ち、4000 では答える。
const DEEPEST: usize = 4096;

/// 読み直す字句の並び。
#[derive(Clone, Debug)]
struct List {
    /// 字句。
    tokens: Rc<[Token]>,
    /// 次に読む番号。
    at: usize,
    /// 展開の結果か。元のソースの字句を戻したものなら偽。
    made: bool,
}

/// 引数を集めている呼び出し。
#[derive(Debug)]
struct Call {
    /// マクロ。
    target: Rc<Macro>,
    /// 名前の字句。
    name: Token,
    /// 名前を読んだすぐ後の、読み直す字句。
    lists: Vec<List>,
    /// 名前を読んだすぐ後までに読んだ、元のソースの字句の数。
    log: usize,
    /// 集めた引数。
    arguments: Vec<Vec<Token>>,
    /// 閉じていない括弧の数。
    depth: u32,
    /// `(` を、展開の結果の中から読んだか。
    inner: bool,
    /// 結果の字句の位置。
    place: Place,
}

/// 展開を続けるもの。
#[derive(Debug, Default)]
pub struct Expander {
    /// 読み直す字句。後ろのものから読む。
    lists: Vec<List>,
    /// 集めている呼び出し。
    calls: Vec<Call>,
    /// 展開を始めてから読んだ、元のソースの字句。
    log: Vec<Token>,
    /// 最後に読んだ字句は、展開の結果か。
    made: bool,
    /// 展開の結果の最初か、すぐ後ろの字句をまだ読んでいないか。
    edge: bool,
    /// 前の字句を渡した後に展開したマクロの名前。
    pub begun: Vec<Token>,
    /// 誤りで止まってあきらめた、一番外の呼び出しの名前。
    pub lost: Option<Token>,
    /// `#if` の式を読んでいて、`defined` を展開しないか。
    pub asking: bool,
}

/// 展開を終えた字句。
#[derive(Debug)]
pub struct Read {
    /// 字句。
    pub token: Token,
    /// この字句の前に展開したマクロの名前。位置は書かれた所。
    pub vanished: Vec<Token>,
}

impl Expander {
    /// 次の字句を、マクロを展開して読む。
    ///
    /// # 契約
    /// - 拒む: 取り込みが要れば [`Stop::Open`]、終わらない展開なら [`Stop::Refused`]
    /// - 後: 展開し終えた字句。引数の中の行の終わりは読み飛ばす @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, state — 途中で止まった展開は続けない
    #[flux_rs::spec(fn(&mut Self, &mut State) -> Result<Read, Stop>)]
    pub fn next(&mut self, state: &mut State) -> Result<Read, Stop> {
        loop {
            state.spend()?;
            let mut token = self.raw(state)?;
            if core::mem::take(&mut self.edge) && token.join == Join::Tight {
                token.join = Join::Spaced;
            }
            let ready = match token.kind {
                Kind::Newline => {
                    if let Some(call) = self.calls.last_mut() {
                        call.follow(&token);
                        None
                    } else {
                        Some(token)
                    }
                }
                Kind::End => Some(self.cut_short(state).absent(Absent::Declined, token)),
                Kind::Word => self.word(state, token)?,
                Kind::Integer | Kind::Float | Kind::String | Kind::Quote | Kind::Mark => Some(token),
            };
            if let Some(token) = self.deliver(state, ready)? {
                let vanished = core::mem::take(&mut self.begun);
                if self.lists.is_empty() {
                    self.log.clear();
                }
                return Ok(Read { token, vanished });
            }
        }
    }

    /// 次の字句を、展開せずに読む。
    ///
    /// # 契約
    /// - 拒む: 指令が止まれば [`Stop`]
    /// - 後: `defined` の後ろの名前に使う @test(sake::guests d3dpreif::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut State) -> Result<Token, Stop>)]
    pub(super) fn raw(&mut self, state: &mut State) -> Result<Token, Stop> {
        match self.again() {
            Some(token) => Ok(token),
            None => self.source(state),
        }
    }

    /// 展開し終えた字句 `ready` を、集めている呼び出しがあればその引数に足す。
    ///
    /// # 契約
    /// - 拒む: 終わらない展開なら [`Stop::Refused`]
    /// - 後: 集めている呼び出しが無ければ、その字句 @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, state — 途中で止まった展開は続けない
    #[flux_rs::spec(fn(&mut Self, &mut State, Option<Token>) -> Result<Option<Token>, Stop>)]
    fn deliver(&mut self, state: &mut State, ready: Option<Token>) -> Result<Option<Token>, Stop> {
        let mut ready = ready;
        while let Some(token) = ready {
            let line = matches!(token.kind, Kind::Newline | Kind::End);
            state.fresh &= line;
            if line || self.calls.is_empty() {
                return Ok(Some(token));
            }
            ready = self.collect(state, token)?;
        }
        Ok(None)
    }

    /// 字句 `tokens` を、次に読み直す。
    #[flux_rs::spec(fn(&mut Self, Rc<[Token]>, bool))]
    fn feed(&mut self, tokens: Rc<[Token]>, made: bool) {
        while self.lists.pop_if(|list| list.at >= list.tokens.len()).is_some() {}
        self.lists.push(List { tokens, at: 0, made });
    }

    /// 読み直す字句の次のもの。
    #[flux_rs::spec(fn(&mut Self) -> Option<Token>)]
    fn again(&mut self) -> Option<Token> {
        while let Some(list) = self.lists.last_mut() {
            if let Some(&token) = list.tokens.get(list.at) {
                list.at = list.at.saturating_add(1);
                self.made = list.made;
                return Some(token);
            }
            self.edge |= list.made;
            self.lists.pop();
        }
        None
    }

    /// 元のソースの次の字句。
    ///
    /// # 契約
    /// - 拒む: 指令が止まれば [`Stop`]
    /// - 後: 展開の途中なら、取りやめるときのために控える。誤りで止まれば、集めている呼び出しも終わらなかった誤りにする @test(sake::guests d3dpremac::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut State) -> Result<Token, Stop>)]
    fn source(&mut self, state: &mut State) -> Result<Token, Stop> {
        self.made = false;
        let token = match state.token() {
            Ok(token) => token,
            Err(stop) => {
                if matches!(stop, Stop::Failed) {
                    self.lost = self.cut_short(state);
                }
                return Err(stop);
            }
        };
        if token.kind != Kind::End {
            self.log.push(token);
        }
        Ok(token)
    }

    /// 名前の字句 `token` を見て、マクロなら展開を始める。
    ///
    /// # 契約
    /// - 拒む: 終わらない展開なら [`Stop::Refused`]
    /// - 後: そのまま渡す字句。展開を始めたら `None`。`#if` の式の `defined` も、そのまま渡す @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, state — 途中で止まった展開は続けない
    #[flux_rs::spec(fn(&mut Self, &mut State, Token) -> Result<Option<Token>, Stop>)]
    fn word(&mut self, state: &mut State, token: Token) -> Result<Option<Token>, Stop> {
        if self.asking && state.sources.bytes(token.text) == b"defined" {
            return Ok(Some(token));
        }
        let Some(target) = state.macros.body(state.sources.bytes(token.text)).cloned() else {
            return Ok(Some(state.builtin(&token).absent(Absent::Declined, token)));
        };
        let made = self.made;
        if target.parameters.is_none() {
            if state.endless(token.text)? {
                return Ok(Some(token));
            }
            self.expand(state, &target, token, token.place, &[])?;
            return Ok(None);
        }
        let (lists, log) = (self.lists.clone(), self.log.len());
        let inner = match self.open(state) {
            Opening::Found(_) => self.made,
            // 引数の中では、後ろの行に `(` のある名前は消える。
            Opening::Below if !self.calls.is_empty() => return Ok(None),
            Opening::Below | Opening::Absent => {
                // 展開の結果の中の名前か、展開の結果の中で集めている引数の名前は、次の字句に置き換わる。
                let next = self.peek().filter(|_| self.calls.last().is_some_and(|call| made || call.inner));
                return Ok(Some(next.absent(Absent::Omitted, Token { bare: true, ..token })));
            }
        };
        if self.calls.len() >= DEEPEST {
            return Err(Stop::Refused(Refusal::DeepMacro));
        }
        state.calling.push(token.text);
        self.calls.push(Call { target, name: token, lists, log, arguments: vec![Vec::new()], depth: 0, inner, place: token.place });
        Ok(None)
    }

    /// 次に読み直す字句。
    fn peek(&self) -> Option<Token> {
        self.lists.iter().rev().find_map(|list| list.tokens.get(list.at)).copied()
    }

    /// 名前 `name` のマクロ `target` を、引数 `arguments` で中身に置き換える。
    ///
    /// # 契約
    /// - 拒む: 字句が増えすぎれば [`Stop::Refused`]
    /// - 後: 結果を、位置 `place` の読み直す字句に足す @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, state — 途中で止まった展開は続けない
    #[flux_rs::spec(fn(&mut Self, &mut State, &Macro, Token, Place, &[Vec<Token>]) -> Result<(), Stop>)]
    fn expand(&mut self, state: &mut State, target: &Macro, name: Token, place: Place, arguments: &[Vec<Token>]) -> Result<(), Stop> {
        if self.calls.is_empty() {
            self.begun.push(name);
        }
        let mut tokens = Self::substitute(state, target, arguments)?;
        for token in &mut tokens {
            token.place = place;
        }
        self.feed(tokens.into(), true);
        self.edge = true;
        Ok(())
    }
}

impl Call {
    /// 引数の中の字句 `token` のソースが違えば、結果の位置をそこへ移す。
    ///
    /// # 契約
    /// - 後: 名前の違うソースの字句の位置 @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Token))]
    fn follow(&mut self, token: &Token) {
        if token.place.name != self.place.name {
            self.place = token.place;
        }
    }
}

/// 字句 `tokens` を並べた文字列の字句の文字。
///
/// # 契約
/// - 後: 間のある字句と、展開した字句の前後に空白 1 つ。`"` と、文字列の中の `\` には `\` を付ける @test(sake::guests d3dpremac::the_default_host_matches_windows)
fn quote(state: &State, tokens: &[Token]) -> Vec<u8> {
    let (mut text, mut before) = (vec![b'"'], None);
    for token in tokens {
        if before.is_some_and(|before| before == Join::Expanded || token.join != Join::Tight) {
            text.push(b' ');
        }
        let bytes = state.sources.bytes(token.text);
        for &byte in bytes {
            if byte == b'"' || (byte == b'\\' && matches!(token.kind, Kind::String | Kind::Word)) {
                text.push(b'\\');
            }
            text.push(byte);
        }
        before = Some(token.join);
    }
    text.push(b'"');
    text
}

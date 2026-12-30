//! 条件の式の、演算子の強さによる読み方。

use super::*;

/// 式を読んでいる途中。
#[derive(Debug, Default)]
pub(super) struct Parser {
    /// 積んだ記号。
    stack: Vec<Symbol>,
    /// 0 で割ったか。
    pub(super) divided: bool,
}

/// 式を終わらせた字句。
#[derive(Clone, Copy, Debug)]
pub(super) enum End {
    /// 値になった式の、次の字句。
    Done(u32, Token),
    /// ここに来ない字句。
    Unexpected(Token),
    /// 記号を積みきれなかったときの、最後に読んだ字句。
    Exhausted(Token),
}

impl Parser {
    /// 記号 `symbol` を積む。
    ///
    /// # 契約
    /// - 拒む: 上限に達したら、最後に読んだ字句 `token` の [`End::Exhausted`] @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 後: 一番上が `symbol`
    /// - 失敗: 変えうる self.stack — 積んだ後に止まる
    #[flux_rs::spec(fn(&mut Self, Symbol, Token) -> Result<(), End>)]
    fn push(&mut self, symbol: Symbol, token: Token) -> Result<(), End> {
        self.stack.push(symbol);
        if self.stack.len() >= SYMBOLS { Err(End::Exhausted(token)) } else { Ok(()) }
    }

    /// 強さ `strength` 以上の 2 つの値の演算子を済ませる。
    ///
    /// # 契約
    /// - 後: 0 で割れば、最初の 1 回だけ位置 `last` の誤りにして、値は 0 @test(sake::guests d3dpreif::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut State, u8, Place))]
    fn reduce(&mut self, state: &mut State, strength: u8, last: Place) {
        while let Some(top) = self.stack.last_chunk() {
            let [left, pair, right] = *top;
            let (Symbol::Value(left), Symbol::Pair(pair), Symbol::Value(right)) = (left, pair, right) else { return };
            if pair.strength() < strength {
                return;
            }
            let value = pair.apply(Sides { left, right }).absent_with(Absent::DividedByZero, || {
                if !core::mem::replace(&mut self.divided, true) {
                    state.report(last, "error X1503", &[b"division by zero in preprocessor expression"]);
                }
                0
            });
            self.replace(3, value);
        }
    }

    /// 上の `count` 個の記号を値 `value` に置き換える。
    #[flux_rs::spec(fn(&mut Self, usize, u32))]
    fn replace(&mut self, count: usize, value: u32) {
        self.stack.truncate(self.stack.len().saturating_sub(count));
        self.stack.push(Symbol::Value(value));
    }

    /// 2 つの値の演算子と `?:` を全て済ませる。
    ///
    /// # 契約
    /// - 後: 上に値が 1 つ残る。`?` だけの組は残る @test(sake::guests d3dpreif::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut State, Place))]
    fn settle(&mut self, state: &mut State, last: Place) {
        self.reduce(state, 0, last);
        while let Some(top) = self.stack.last_chunk() {
            let [which, question, yes, colon, no] = *top;
            let (Symbol::Value(which), Symbol::Question, Symbol::Value(yes)) = (which, question, yes) else { return };
            let (Symbol::Colon, Symbol::Value(no)) = (colon, no) else { return };
            self.replace(5, if which == 0 { no } else { yes });
        }
    }

    /// 値の来る所に来た字句。
    ///
    /// # 契約
    /// - 拒む: 値でなければ、読むのを終える理由
    /// - 後: 値を積んで真か、前に付く記号を積んで偽 @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, state, reader — 合わない字句までを読む
    #[flux_rs::spec(fn(&mut Self, &mut State, &mut Reader, &Item, &mut Place) -> Result<Result<bool, End>, Stop>)]
    pub(super) fn operand(&mut self, state: &mut State, reader: &mut Reader, item: &Item, last: &mut Place) -> Result<Result<bool, End>, Stop> {
        let token = item.token;
        let bytes = state.sources.bytes(token.text);
        let value = match token.kind {
            Kind::Integer => u32::try_from(scan::value(bytes).value).ok(),
            Kind::Word if bytes == b"defined" => match Self::defined(state, reader, last)? {
                Ok(value) => Some(value),
                Err(end) => return Ok(Err(end)),
            },
            Kind::Word => {
                if let Some((class, text)) = item.extra {
                    state.report(token.place, class, &[text]);
                }
                Some(0)
            }
            Kind::Mark => {
                let symbol = if bytes == b"(" { Some(Symbol::Open) } else { Single::new(bytes).map(Symbol::Single) };
                return Ok(match symbol {
                    Some(symbol) => self.push(symbol, token).map(|()| false),
                    None => Err(End::Unexpected(token)),
                });
            }
            Kind::Float | Kind::String | Kind::Quote | Kind::Newline | Kind::End => None,
        };
        let Some(value) = value else { return Ok(Err(End::Unexpected(token))) };
        if let Err(end) = self.push(Symbol::Value(value), token) {
            return Ok(Err(end));
        }
        self.prefixes();
        Ok(Ok(true))
    }

    /// 値の前に付く演算子を済ませる。
    ///
    /// # 契約
    /// - 後: 一番上は値で、その下は前に付く演算子でない @test(sake::guests d3dpreif::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self))]
    fn prefixes(&mut self) {
        while let Some(top) = self.stack.last_chunk() {
            let [single, value] = *top;
            let (Symbol::Single(single), Symbol::Value(value)) = (single, value) else { return };
            self.replace(2, single.apply(value));
        }
    }

    /// `defined` の後ろの名前。
    ///
    /// # 契約
    /// - 拒む: 名前でなければ、その字句。展開が続けられなければ [`Stop`]
    /// - 後: 展開せずに読み、[`State::defined`] なら 1 @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 失敗: 変えうる state, reader, last — 合わない字句までを読む
    #[flux_rs::spec(fn(&mut State, &mut Reader, &mut Place) -> Result<Result<u32, End>, Stop>)]
    fn defined(state: &mut State, reader: &mut Reader, last: &mut Place) -> Result<Result<u32, End>, Stop> {
        let mut name = reader.expander.raw(state)?;
        let open = state.sources.is(&name, b"(");
        if open {
            name = reader.expander.raw(state)?;
        }
        if name.kind != Kind::Word || state.sources.bytes(name.text) == b"defined" {
            return Ok(Err(End::Unexpected(name)));
        }
        *last = name.place;
        let known = state.defined(name.text)?;
        if open {
            let close = reader.expander.raw(state)?;
            if !state.sources.is(&close, b")") {
                return Ok(Err(End::Unexpected(close)));
            }
            *last = close.place;
        }
        Ok(Ok(u32::from(known)))
    }

    /// 値の後ろに来た字句 `token`。
    ///
    /// # 契約
    /// - 拒む: 演算子でなければ、読むのを終える理由
    /// - 後: 次に値が来るなら偽 @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, state.errors, state.warnings, state.wrong — 前の演算子は済ませる
    #[flux_rs::spec(fn(&mut Self, &mut State, Token, Place) -> Result<bool, End>)]
    pub(super) fn operator(&mut self, state: &mut State, token: Token, last: Place) -> Result<bool, End> {
        let mark = if token.kind == Kind::Mark { state.sources.bytes(token.text).to_vec() } else { Vec::new() };
        if let Some(pair) = Pair::new(&mark) {
            self.reduce(state, pair.strength(), last);
            self.push(Symbol::Pair(pair), token)?;
            return Ok(false);
        }
        if mark == b"?" {
            self.reduce(state, 0, last);
            if self.asked() {
                return Err(End::Unexpected(token));
            }
            self.push(Symbol::Question, token)?;
            return Ok(false);
        }
        if mark == b":" {
            self.reduce(state, 0, last);
            if self.asked() {
                self.push(Symbol::Colon, token)?;
                return Ok(false);
            }
        }
        self.settle(state, last);
        let Some(Symbol::Value(value)) = self.stack.pop() else { return Err(End::Unexpected(token)) };
        match self.stack.last() {
            None => Err(End::Done(value, token)),
            Some(Symbol::Open) if mark == b")" => {
                self.replace(1, value);
                self.prefixes();
                Ok(true)
            }
            Some(_) => Err(End::Unexpected(token)),
        }
    }

    /// 一番上が、`?` の後ろの値か。
    ///
    /// # 契約
    /// - 後: 上の 2 つが `?` と値なら真 @test(sake::guests d3dpreif::the_default_host_matches_windows)
    fn asked(&self) -> bool {
        let Some(top) = self.stack.last_chunk() else { return false };
        let [question, value] = *top;
        matches!((question, value), (Symbol::Question, Symbol::Value(_)))
    }
}

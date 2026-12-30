//! 引数を取るマクロの、引数の集め方と置き換え。

use super::*;

impl Expander {
    /// 次が `(` なら読む。
    ///
    /// # 契約
    /// - 後: 読んだ `(` が展開の結果のものかは self.made に残る。元のソースでは空白だけを挟める @test(sake::guests d3dpremac::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut State) -> Opening)]
    pub(super) fn open(&mut self, state: &mut State) -> Opening {
        if let Some(next) = self.peek() {
            if !state.sources.is(&next, b"(") {
                return Opening::Absent;
            }
            self.again();
            self.edge = false;
            return Opening::Found(next);
        }
        let file = state.included.last_mut().absent(Absent::Empty, &mut state.main);
        let opening = file.lexer.open(&state.sources);
        if let Opening::Found(open) = opening {
            self.made = false;
            self.log.push(open);
        }
        opening
    }

    /// ソースが終わったので、集めている呼び出しを全てあきらめる。
    ///
    /// # 契約
    /// - 拒む: 集めていなければ `None`
    /// - 後: 内側から順に X1515 を足して、一番外の名前。終わりの字句は、もう一度読まれる @test(sake::guests d3dpremac::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut State) -> Option<Token>)]
    pub(super) fn cut_short(&mut self, state: &mut State) -> Option<Token> {
        let mut outer = None;
        while let Some(call) = self.calls.pop() {
            state.calling.pop();
            state.report(call.name.place, "error X1515", &[b"unexpected end of file in macro expansion"]);
            outer = Some(Token { bare: true, ..call.name });
        }
        outer
    }

    /// 呼び出しに失敗した名前 `name` を囲む呼び出しも、全て失敗させる。
    ///
    /// # 契約
    /// - 後: 内側から順に X1516 を足して、一番外の名前 @test(sake::guests d3dpremac::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut State, Token) -> Token)]
    fn abort(&mut self, state: &mut State, name: Token) -> Token {
        let mut outer = name;
        while let Some(call) = self.calls.pop() {
            state.calling.pop();
            Self::miscounted(state, &call.name);
            outer = call.name;
        }
        Token { bare: true, ..outer }
    }

    /// 引数の数が合わないことを誤りに足す。
    ///
    /// # 契約
    /// - 後: 名前の位置の X1516 の文 @test(sake::guests d3dpremac::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut State, &Token))]
    fn miscounted(state: &mut State, name: &Token) {
        let text = state.sources.bytes(name.text).to_vec();
        state.report(name.place, "error X1516", &[b"not enough actual parameters for macro '", &text, b"'"]);
    }

    /// 字句 `token` を、集めている一番内側の呼び出しの引数に足す。
    ///
    /// # 契約
    /// - 拒む: 終わらない展開なら [`Stop::Refused`]
    /// - 後: 呼び出しが終わって名前だけが残れば、その名前。括弧はどの種類でも閉じ合う。外側で閉じる括弧は呼び出しを終え、`)` でなければ読み直す @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, state — 途中で止まった展開は続けない
    #[flux_rs::spec(fn(&mut Self, &mut State, Token) -> Result<Option<Token>, Stop>)]
    pub(super) fn collect(&mut self, state: &mut State, token: Token) -> Result<Option<Token>, Stop> {
        let mark = if token.kind == Kind::Mark { state.sources.bytes(token.text) } else { b"" };
        let Some(call) = self.calls.last_mut() else { return Ok(Some(token)) };
        call.follow(&token);
        match mark {
            b"(" | b"[" | b"{" => call.depth = call.depth.saturating_add(1),
            b")" | b"]" | b"}" if call.depth == 0 => {
                if mark != b")" {
                    self.feed(Rc::from([token]), false);
                }
                return self.finish(state, token.place);
            }
            b")" | b"]" | b"}" => call.depth = call.depth.saturating_sub(1),
            b"," if call.depth == 0 => {
                call.arguments.push(Vec::new());
                return Ok(None);
            }
            _ => {}
        }
        if let Some(argument) = call.arguments.last_mut() {
            argument.push(token);
        }
        Ok(None)
    }

    /// 集め終えた呼び出しを展開する。
    ///
    /// # 契約
    /// - 拒む: 終わらない展開なら [`Stop::Refused`]
    /// - 後: 数が違うか空の引数があれば、囲む呼び出しも失敗させて、一番外の名前。終わらない展開になるマクロなら、読んだ元のソースの字句を戻して、名前だけ @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, state — 途中で止まった展開は続けない
    #[flux_rs::spec(fn(&mut Self, &mut State, Place) -> Result<Option<Token>, Stop>)]
    fn finish(&mut self, state: &mut State, close: Place) -> Result<Option<Token>, Stop> {
        let Some(call) = self.calls.pop() else { return Ok(None) };
        state.calling.pop();
        if call.target.parameters != Some(call.arguments.len()) || call.arguments.iter().any(Vec::is_empty) {
            Self::miscounted(state, &call.name);
            return Ok(Some(self.abort(state, call.name)));
        }
        if state.endless(call.name.text)? {
            let read = self.log.get(call.log..).absent_default(Absent::PastEnd);
            self.lists = call.lists;
            if !read.is_empty() {
                self.lists.insert(0, List { tokens: read.into(), at: 0, made: false });
            }
            return Ok(Some(call.name));
        }
        let place = Place { last_line: close.last_line, last: close.last, ..call.place };
        self.expand(state, &call.target, call.name, place, &call.arguments)?;
        Ok(None)
    }

    /// マクロ `target` の中身の、引数を置き換えて `#` と `##` を済ませたもの。
    ///
    /// # 契約
    /// - 拒む: 字句が増えすぎれば [`Stop::Refused`]
    /// - 後: 引数の無いマクロでは `#` も `##` もただの字句。先頭と最後の `##` と、字句の残らなかったつなぎの後ろの `##` はそのまま残し、最後の `#` は消える @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 失敗: 変えうる state — 途中で止まった展開は続けない
    #[flux_rs::spec(fn(&mut State, &Macro, &[Vec<Token>]) -> Result<Vec<Token>, Stop>)]
    pub(super) fn substitute(state: &mut State, target: &Macro, arguments: &[Vec<Token>]) -> Result<Vec<Token>, Stop> {
        let own = |token: Token| Token { join: Join::Expanded, ..token };
        if target.parameters.is_none() {
            return Ok(target.body.iter().map(|part| own(part.token)).collect());
        }
        let (mut out, mut parts, mut paste): (Vec<Token>, _, Option<Token>) = (Vec::new(), target.body.iter(), None);
        let mut empty = true;
        while let Some(part) = parts.next() {
            state.spend()?;
            if state.sources.is(&part.token, b"##") {
                if empty {
                    empty = false;
                    out.push(own(part.token));
                } else {
                    paste = paste.or(Some(part.token));
                }
                continue;
            }
            let made: Vec<Token> = if state.sources.is(&part.token, b"#") {
                let Some(next) = parts.next() else { continue };
                let single = [Token { join: Join::Tight, ..next.token }];
                let quoted = next.parameter.and_then(|index| arguments.get(index)).map(Vec::as_slice).absent(Absent::PastEnd, &single[..]);
                let text = quote(state, quoted);
                let place = Place::point(state.file().lexer.name, super::super::token::Spot { line: 1, column: 1 });
                vec![own(state.first(&text, place))]
            } else if let Some(argument) = part.parameter.and_then(|index| arguments.get(index)) {
                argument.clone()
            } else {
                vec![own(part.token)]
            };
            let made = if paste.take().is_some() { Self::join(state, &mut out, made) } else { made };
            empty = made.is_empty();
            for _ in &made {
                state.spend()?;
            }
            out.extend(made);
        }
        out.extend(paste.map(own));
        Ok(out)
    }

    /// 結果 `out` の最後の字句と、`made` の最初の字句をつなげて切り直す。
    ///
    /// # 契約
    /// - 後: つなげた文字を切った字句と、`made` の残り。`out` の最後の字句は除く @test(sake::guests d3dpremac::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut State, &mut Vec<Token>, Vec<Token>) -> Vec<Token>)]
    pub(super) fn join(state: &mut State, out: &mut Vec<Token>, made: Vec<Token>) -> Vec<Token> {
        let (Some(left), Some(right)) = (out.pop(), made.first()) else { return made };
        let text = [state.sources.bytes(left.text), state.sources.bytes(right.text)].concat();
        let (line, name) = (state.file().lexer.line, state.file().lexer.name);
        let cut = state.cut(&text, Blame::Fixed(Place::point(name, super::super::token::Spot { line, column: 1 })), name);
        let cut = cut.tokens.into_iter().map(|token| Token { join: Join::Expanded, ..token });
        cut.chain(made.into_iter().skip(1)).collect()
    }
}

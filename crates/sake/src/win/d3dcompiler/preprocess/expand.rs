//! マクロの展開。字句を 1 つずつ、展開を終えたものとして渡す。

use std::rc::Rc;

use super::lexer::Blame;
use super::state::{Macro, State, Stop};
use super::super::cases::D3dcompilerCase;
use super::token::{Join, Kind, Place, Token};

/// 重ねて集められる引数の深さの上限。Windows は 10000 では落ち、4000 では答える。
const DEEPEST: usize = 4096;

/// 元のソースの名前から始まった展開。
#[derive(Clone, Copy, Debug)]
struct Root {
    /// 始めた順の番号。
    number: u32,
    /// 名前の字句。
    name: Token,
}

/// 読み直す字句の並び。
#[derive(Clone, Debug)]
struct List {
    /// 字句。
    tokens: Rc<[Token]>,
    /// 次に読む番号。
    at: usize,
    /// 展開の結果なら、その始まり。元のソースの字句を戻したものなら `None`。
    root: Option<Root>,
}

/// 引数を集めている呼び出し。
#[derive(Debug)]
struct Call {
    /// マクロ。
    target: Rc<Macro>,
    /// 名前の字句。
    name: Token,
    /// 名前を読んだ展開の始まり。
    root: Option<Root>,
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
pub(super) struct Expander {
    /// 読み直す字句。後ろのものから読む。
    lists: Vec<List>,
    /// 集めている呼び出し。
    calls: Vec<Call>,
    /// 展開を始めてから読んだ、元のソースの字句。
    log: Vec<Token>,
    /// 最後に読んだ字句の、展開の始まり。
    root: Option<Root>,
    /// 始めた展開の数。
    started: u32,
    /// 前の字句を渡した後に始めた展開。
    begun: Vec<Root>,
}

/// 展開を終えた字句。
#[derive(Debug)]
pub(super) struct Read {
    /// 字句。
    pub(super) token: Token,
    /// この字句の前に、何も残さず消えたマクロの名前。
    pub(super) vanished: Vec<Token>,
}

impl Expander {
    /// 次の字句を、マクロを展開して読む。
    ///
    /// # 契約
    /// - 拒む: 取り込みが要れば [`Stop::Open`]、終わらない展開なら [`Stop::Refused`]
    /// - 後: 展開し終えた字句。引数の中の行の終わりは読み飛ばす @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: self, state
    /// - 失敗: 変えうる self, state — 途中で止まった展開は続けない
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self, &mut State) -> Result<Read, Stop>)]
    pub(super) fn next(&mut self, state: &mut State) -> Result<Read, Stop> {
        loop {
            state.spend()?;
            let token = self.raw(state)?;
            let ready = match token.kind {
                Kind::Newline => {
                    if let Some(call) = self.calls.last_mut() {
                        call.follow(&token);
                        None
                    } else {
                        Some(token)
                    }
                }
                Kind::End => self.cut_short(state, token),
                Kind::Word => self.word(state, token)?,
                Kind::Integer | Kind::Float | Kind::String | Kind::Quote | Kind::Mark => Some(token),
            };
            if let Some(token) = self.deliver(state, ready)? {
                let own = self.root.map(|root| root.number);
                let vanished = self.begun.drain(..).filter(|root| Some(root.number) != own).map(|root| root.name).collect();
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
    /// - 変える: self, state
    /// - 失敗: 変えうる self, state — 指令の途中で止まる
    ///
    /// 篩型で絞らない: 引数が無い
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
    /// - 変える: self, state
    /// - 失敗: 変えうる self, state — 途中で止まった展開は続けない
    ///
    /// 篩型で絞らない: 字句はどの値でも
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
    ///
    /// # 契約
    /// - 後: 読み終えた並びは取り除いてから足す
    /// - 変える: self.lists
    ///
    /// 篩型で絞らない: 字句はどの値でも
    #[flux_rs::spec(fn(&mut Self, Rc<[Token]>, Option<Root>))]
    fn feed(&mut self, tokens: Rc<[Token]>, root: Option<Root>) {
        while self.lists.pop_if(|list| list.at >= list.tokens.len()).is_some() {}
        self.lists.push(List { tokens, at: 0, root });
    }

    /// 読み直す字句の次のもの。
    ///
    /// # 契約
    /// - 拒む: 残っていなければ `None`
    /// - 後: 後ろの並びから順に読む
    /// - 変える: self.lists, self.root
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self) -> Option<Token>)]
    fn again(&mut self) -> Option<Token> {
        while let Some(list) = self.lists.last_mut() {
            if let Some(&token) = list.tokens.get(list.at) {
                list.at = list.at.saturating_add(1);
                self.root = list.root;
                return Some(token);
            }
            self.lists.pop();
        }
        None
    }

    /// 元のソースの次の字句。
    ///
    /// # 契約
    /// - 拒む: 指令が止まれば [`Stop`]
    /// - 後: 展開の途中なら、取りやめるときのために控える。誤りで止まれば、集めている呼び出しも終わらなかった誤りにする @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: self, state
    /// - 失敗: 変えうる self, state — 指令の途中で止まる
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self, &mut State) -> Result<Token, Stop>)]
    fn source(&mut self, state: &mut State) -> Result<Token, Stop> {
        self.root = None;
        let token = match state.next() {
            Ok(token) => token,
            Err(stop) => {
                if matches!(stop, Stop::Failed) {
                    self.cut_short(state, super::NOTHING);
                }
                return Err(stop);
            }
        };
        if !token.ends() {
            self.log.push(token);
        }
        Ok(token)
    }

    /// 名前の字句 `token` を見て、マクロなら展開を始める。
    ///
    /// # 契約
    /// - 拒む: 終わらない展開なら [`Stop::Refused`]
    /// - 後: そのまま渡す字句。展開を始めたら `None` @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: self, state
    /// - 失敗: 変えうる self, state — 途中で止まった展開は続けない
    ///
    /// 篩型で絞らない: 字句はどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut State, Token) -> Result<Option<Token>, Stop>)]
    fn word(&mut self, state: &mut State, token: Token) -> Result<Option<Token>, Stop> {
        let Some(target) = state.macros.get(state.sources.bytes(token.text)).cloned() else {
            return Ok(Some(state.builtin(&token).unwrap_or(token)));
        };
        let root = self.root;
        if target.parameters.is_none() {
            if state.endless(token.text)? {
                return Ok(Some(token));
            }
            self.expand(state, &target, root.map_or(token, |root| root.name), root, token.place, &[])?;
            return Ok(None);
        }
        let (lists, log) = (self.lists.clone(), self.log.len());
        let Some(inner) = self.open(state) else {
            // 展開の結果の中で集めている引数では、`(` の続かない名前は、次の字句に置き換わる。
            let next = self.peek().filter(|_| self.calls.last().is_some_and(|call| call.inner));
            return Ok(Some(next.unwrap_or(Token { bare: true, ..token })));
        };
        if self.calls.len() >= DEEPEST {
            return Err(Stop::Refused(D3dcompilerCase::DeepMacro));
        }
        state.calling.push(token.text);
        self.calls.push(Call { target, name: token, root, lists, log, arguments: vec![Vec::new()], depth: 0, inner, place: token.place });
        Ok(None)
    }

    /// 次に読み直す字句。
    ///
    /// # 契約
    /// - 拒む: 残っていなければ `None`
    /// - 後: 読んだことにしない
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&Self) -> Option<Token>)]
    fn peek(&self) -> Option<Token> {
        self.lists.iter().rev().find_map(|list| list.tokens.get(list.at)).copied()
    }

    /// 次が `(` なら読む。
    ///
    /// # 契約
    /// - 拒む: 次が `(` でなければ `None`。元のソースでは空白だけを挟める
    /// - 後: `(` を展開の結果の中から読んだか @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: self, state
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self, &mut State) -> Option<bool>)]
    fn open(&mut self, state: &mut State) -> Option<bool> {
        if let Some(next) = self.peek() {
            if !state.sources.is(&next, b"(") {
                return None;
            }
            self.again();
            return Some(self.root.is_some());
        }
        let file = state.included.last_mut().unwrap_or(&mut state.main);
        let open = file.lexer.open(&state.sources)?;
        self.log.push(open);
        Some(false)
    }

    /// ソースが終わったので、集めている呼び出しを全てあきらめる。
    ///
    /// # 契約
    /// - 後: 集めていなければ終わりの字句。集めていれば、内側に X1515、外側に X1516 を足して、一番外の名前 @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: self, state
    ///
    /// 篩型で絞らない: 字句は終わりの字句
    #[flux_rs::spec(fn(&mut Self, &mut State, Token) -> Option<Token>)]
    fn cut_short(&mut self, state: &mut State, end: Token) -> Option<Token> {
        let Some(call) = self.calls.pop() else { return Some(end) };
        state.calling.pop();
        state.queue.push_front(end);
        state.report(call.name.place, "error X1515", &[b"unexpected end of file in macro expansion"]);
        Some(self.abort(state, call.name))
    }

    /// 呼び出しに失敗した名前 `name` を囲む呼び出しも、全て失敗させる。
    ///
    /// # 契約
    /// - 後: 内側から順に X1516 を足して、一番外の名前 @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: self, state
    ///
    /// 篩型で絞らない: 字句はどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut State, Token) -> Token)]
    fn abort(&mut self, state: &mut State, name: Token) -> Token {
        let mut outer = name;
        while let Some(call) = self.calls.pop() {
            state.calling.pop();
            self.miscounted(state, &call.name);
            outer = call.name;
        }
        Token { bare: true, ..outer }
    }

    /// 引数の数が合わないことを誤りに足す。
    ///
    /// # 契約
    /// - 後: 名前の位置の X1516 の文 @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: state.errors
    ///
    /// 篩型で絞らない: 字句はどの値でも
    #[flux_rs::spec(fn(&Self, &mut State, &Token))]
    fn miscounted(&self, state: &mut State, name: &Token) {
        let text = state.sources.bytes(name.text).to_vec();
        state.report(name.place, "error X1516", &[b"not enough actual parameters for macro '", &text, b"'"]);
    }

    /// 字句 `token` を、集めている一番内側の呼び出しの引数に足す。
    ///
    /// # 契約
    /// - 拒む: 終わらない展開なら [`Stop::Refused`]
    /// - 後: 呼び出しが終わって名前だけが残れば、その名前。括弧はどの種類でも閉じ合う。外側で閉じる括弧は呼び出しを終え、`)` でなければ読み直す @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: self, state
    /// - 失敗: 変えうる self, state — 途中で止まった展開は続けない
    ///
    /// 篩型で絞らない: 字句はどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut State, Token) -> Result<Option<Token>, Stop>)]
    fn collect(&mut self, state: &mut State, token: Token) -> Result<Option<Token>, Stop> {
        let mark = if token.kind == Kind::Mark { state.sources.bytes(token.text) } else { b"" };
        let Some(call) = self.calls.last_mut() else { return Ok(Some(token)) };
        call.follow(&token);
        match mark {
            b"(" | b"[" | b"{" => call.depth = call.depth.saturating_add(1),
            b")" | b"]" | b"}" => match call.depth.checked_sub(1) {
                Some(depth) => call.depth = depth,
                None => {
                    if mark != b")" {
                        self.feed(Rc::from([token]), None);
                    }
                    return self.finish(state, token.place);
                }
            },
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
    /// - 変える: self, state
    /// - 失敗: 変えうる self, state — 途中で止まった展開は続けない
    ///
    /// 篩型で絞らない: 位置は閉じる括弧のもの
    #[flux_rs::spec(fn(&mut Self, &mut State, Place) -> Result<Option<Token>, Stop>)]
    fn finish(&mut self, state: &mut State, close: Place) -> Result<Option<Token>, Stop> {
        let Some(call) = self.calls.pop() else { return Ok(None) };
        state.calling.pop();
        if call.target.parameters != Some(call.arguments.len()) || call.arguments.iter().any(Vec::is_empty) {
            self.miscounted(state, &call.name);
            return Ok(Some(self.abort(state, call.name)));
        }
        if state.endless(call.name.text)? {
            let read = self.log.get(call.log..).unwrap_or_default();
            self.lists = call.lists;
            if !read.is_empty() {
                self.lists.insert(0, List { tokens: read.into(), at: 0, root: None });
            }
            self.root = call.root;
            return Ok(Some(call.name));
        }
        let place = Place { last_line: close.last_line, last: close.last, ..call.place };
        self.expand(state, &call.target, call.name, call.root, place, &call.arguments)?;
        Ok(None)
    }

    /// 名前 `name` のマクロ `target` を、引数 `arguments` で中身に置き換える。
    ///
    /// # 契約
    /// - 拒む: 字句が増えすぎれば [`Stop::Refused`]
    /// - 後: 結果を、位置 `place` の読み直す字句に足す @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: self, state
    /// - 失敗: 変えうる self, state — 途中で止まった展開は続けない
    ///
    /// 篩型で絞らない: 引数の数は確かめてある
    #[flux_rs::spec(fn(&mut Self, &mut State, &Macro, Token, Option<Root>, Place, &[Vec<Token>]) -> Result<(), Stop>)]
    fn expand(&mut self, state: &mut State, target: &Macro, name: Token, root: Option<Root>, place: Place, arguments: &[Vec<Token>]) -> Result<(), Stop> {
        let root = root.unwrap_or_else(|| {
            self.started = self.started.wrapping_add(1);
            Root { number: self.started, name }
        });
        if self.calls.is_empty() && self.begun.last().map(|last| last.number) != Some(root.number) {
            self.begun.push(root);
        }
        let mut tokens = self.substitute(state, target, arguments)?;
        for token in &mut tokens {
            token.place = place;
        }
        self.feed(tokens.into(), Some(root));
        Ok(())
    }

    /// マクロ `target` の中身の、引数を置き換えて `#` と `##` を済ませたもの。
    ///
    /// # 契約
    /// - 拒む: 字句が増えすぎれば [`Stop::Refused`]
    /// - 後: 引数の無いマクロでは `#` も `##` もただの字句。先頭と最後の `##` はそのまま残し、最後の `#` は消える @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: state
    /// - 失敗: 変えうる state — 途中で止まった展開は続けない
    ///
    /// 篩型で絞らない: 引数の数は確かめてある
    #[flux_rs::spec(fn(&Self, &mut State, &Macro, &[Vec<Token>]) -> Result<Vec<Token>, Stop>)]
    fn substitute(&self, state: &mut State, target: &Macro, arguments: &[Vec<Token>]) -> Result<Vec<Token>, Stop> {
        let own = |token: Token| Token { join: Join::Expanded, ..token };
        if target.parameters.is_none() {
            return Ok(target.body.iter().map(|part| own(part.token)).collect());
        }
        let (mut out, mut parts, mut paste): (Vec<Token>, _, Option<Token>) = (Vec::new(), target.body.iter(), None);
        while let Some(part) = parts.next() {
            state.spend()?;
            if state.sources.is(&part.token, b"##") {
                if out.is_empty() {
                    out.push(own(part.token));
                } else {
                    paste = paste.or(Some(part.token));
                }
                continue;
            }
            let made: Vec<Token> = if state.sources.is(&part.token, b"#") {
                let Some(next) = parts.next() else { continue };
                let single = [Token { join: Join::Tight, ..next.token }];
                let quoted = next.parameter.and_then(|index| arguments.get(index)).map_or(&single[..], Vec::as_slice);
                let text = quote(state, quoted);
                let place = Place::point(state.file().lexer.name, 1, 1);
                state.cut(&text, Blame::Fixed(place), place.name).tokens.into_iter().map(own).collect()
            } else if let Some(argument) = part.parameter.and_then(|index| arguments.get(index)) {
                argument.clone()
            } else {
                vec![own(part.token)]
            };
            let made = if paste.take().is_some() { self.join(state, &mut out, made) } else { made };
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
    /// - 変える: state, out
    ///
    /// 篩型で絞らない: 字句はどの値でも
    #[flux_rs::spec(fn(&Self, &mut State, &mut Vec<Token>, Vec<Token>) -> Vec<Token>)]
    fn join(&self, state: &mut State, out: &mut Vec<Token>, made: Vec<Token>) -> Vec<Token> {
        let (Some(left), Some(right)) = (out.pop(), made.first()) else { return made };
        let text = [state.sources.bytes(left.text), state.sources.bytes(right.text)].concat();
        let (line, name) = (state.file().lexer.line, state.file().lexer.name);
        let cut = state.cut(&text, Blame::Fixed(Place::point(name, line, 1)), name);
        let cut = cut.tokens.into_iter().map(|token| Token { join: Join::Expanded, ..token });
        cut.chain(made.into_iter().skip(1)).collect()
    }
}

impl Call {
    /// 引数の中の字句 `token` のソースが違えば、結果の位置をそこへ移す。
    ///
    /// # 契約
    /// - 後: 名前の違うソースの字句の位置 @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    /// - 変える: self.place
    ///
    /// 篩型で絞らない: 字句はどの値でも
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
///
/// 篩型で絞らない: 字句はどの値でも
#[flux_rs::spec(fn(&State, &[Token]) -> Vec<u8>)]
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

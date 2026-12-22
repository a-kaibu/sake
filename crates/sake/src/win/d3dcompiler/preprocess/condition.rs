//! `#if` と `#elif` の式。

use super::expand::{Expander, Read};
use super::scan;
use super::state::{State, Stop};
use super::token::{Kind, Place, Token};

/// 積める記号の数の上限。
const SYMBOLS: usize = 9998;

/// 式の答え。
#[derive(Clone, Copy, Debug)]
pub(super) struct Answer {
    /// 値が 0 でないか。式に誤りがあれば `None`。
    pub(super) value: Option<bool>,
    /// 式の次の字句。式に誤りがあれば、行の終わりまで済ませてあり `None`。
    pub(super) next: Option<Token>,
}

/// 2 つの値の演算子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pair {
    /// `||`
    Or,
    /// `&&`
    And,
    /// `|`
    BitOr,
    /// `^`
    BitXor,
    /// `&`
    BitAnd,
    /// `==`
    Equal,
    /// `!=`
    Unequal,
    /// `<`
    Less,
    /// `>`
    Greater,
    /// `<=`
    AtMost,
    /// `>=`
    AtLeast,
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `*`
    Multiply,
    /// `/`
    Divide,
}

/// 前に付く演算子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Single {
    /// `!`
    Not,
    /// `-`
    Minus,
    /// `+`
    Plus,
}

/// 積んだ記号。
#[derive(Clone, Copy, Debug)]
enum Symbol {
    /// 値。
    Value(u32),
    /// 2 つの値の演算子。
    Pair(Pair),
    /// 前に付く演算子。
    Single(Single),
    /// `(`
    Open,
    /// `?`
    Question,
    /// `:`
    Colon,
}

impl Pair {
    /// 記号 `mark` の演算子。
    ///
    /// # 契約
    /// - 拒む: 他の記号なら `None` (`%`・`<<`・`>>`・`~`・`,` は無い) @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 後: 記号ごとの演算子
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&[u8]) -> Option<Self>)]
    pub(super) const fn new(mark: &[u8]) -> Option<Self> {
        match mark {
            b"||" => Some(Self::Or),
            b"&&" => Some(Self::And),
            b"|" => Some(Self::BitOr),
            b"^" => Some(Self::BitXor),
            b"&" => Some(Self::BitAnd),
            b"==" => Some(Self::Equal),
            b"!=" => Some(Self::Unequal),
            b"<" => Some(Self::Less),
            b">" => Some(Self::Greater),
            b"<=" => Some(Self::AtMost),
            b">=" => Some(Self::AtLeast),
            b"+" => Some(Self::Add),
            b"-" => Some(Self::Subtract),
            b"*" => Some(Self::Multiply),
            b"/" => Some(Self::Divide),
            _ => None,
        }
    }

    /// 結び付きの強さ。大きいほど強い。
    ///
    /// # 契約
    /// - 後: C と同じ順 @test(sake::guests d3dpreif::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(Self) -> u8)]
    const fn strength(self) -> u8 {
        match self {
            Self::Or => 1,
            Self::And => 2,
            Self::BitOr => 3,
            Self::BitXor => 4,
            Self::BitAnd => 5,
            Self::Equal | Self::Unequal => 6,
            Self::Less | Self::Greater | Self::AtMost | Self::AtLeast => 7,
            Self::Add | Self::Subtract => 8,
            Self::Multiply | Self::Divide => 9,
        }
    }

    /// 値 `left` と `right` の答え。
    ///
    /// # 契約
    /// - 拒む: 0 で割れば `None`
    /// - 後: 符号の無い 32 ビットの答え @kani(d3dcompiler_preprocess_values)
    ///
    /// 篩型で絞らない: 値はどれでも
    #[flux_rs::spec(fn(Self, u32, u32) -> Option<u32>)]
    pub(super) fn apply(self, left: u32, right: u32) -> Option<u32> {
        Some(match self {
            Self::Or => u32::from(left != 0 || right != 0),
            Self::And => u32::from(left != 0 && right != 0),
            Self::BitOr => left | right,
            Self::BitXor => left ^ right,
            Self::BitAnd => left & right,
            Self::Equal => u32::from(left == right),
            Self::Unequal => u32::from(left != right),
            Self::Less => u32::from(left < right),
            Self::Greater => u32::from(left > right),
            Self::AtMost => u32::from(left <= right),
            Self::AtLeast => u32::from(left >= right),
            Self::Add => left.wrapping_add(right),
            Self::Subtract => left.wrapping_sub(right),
            Self::Multiply => left.wrapping_mul(right),
            Self::Divide => return left.checked_div(right),
        })
    }
}

impl Single {
    /// 記号 `mark` の演算子。
    ///
    /// # 契約
    /// - 拒む: 他の記号なら `None`
    /// - 後: 記号ごとの演算子
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&[u8]) -> Option<Self>)]
    const fn new(mark: &[u8]) -> Option<Self> {
        match mark {
            b"!" => Some(Self::Not),
            b"-" => Some(Self::Minus),
            b"+" => Some(Self::Plus),
            _ => None,
        }
    }

    /// 値 `value` の答え。
    ///
    /// # 契約
    /// - 後: 符号の無い 32 ビットの答え @test(sake::guests d3dpreif::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどれでも
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    fn apply(self, value: u32) -> u32 {
        match self {
            Self::Not => u32::from(value == 0),
            Self::Minus => value.wrapping_neg(),
            Self::Plus => value,
        }
    }
}

/// 式の字句を読むもの。
#[derive(Debug)]
struct Reader {
    /// マクロの展開。
    expander: Expander,
    /// 式を続けられない名前の位置。その後は行の終わりが続く。
    fatal: Option<Place>,
}

/// 式の字句。
#[derive(Debug)]
struct Item {
    /// 字句。
    token: Token,
    /// 続けられない名前の前に消えたマクロがあるときの、値として使ったときの誤り。
    extra: Option<(&'static str, &'static [u8])>,
}

/// 整数の式でないことの誤り。
const BROKEN: (&str, &[u8]) = ("error X1518", b"invalid or unsupported integer constant expression");
/// 引数のあるマクロが消えた後の誤り。
const FUNCTIONAL: (&str, &[u8]) = ("error X1517", b"functional defines in preprocessor expressions not yet implemented");

impl Reader {
    /// 式の次の字句。
    ///
    /// # 契約
    /// - 拒む: 展開が続けられなければ [`Stop`]
    /// - 後: 呼ばれなかった引数のあるマクロの名前と、誤りで止まった呼び出しの名前と、消えたマクロだけの終わりは、続けられない名前になる @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 変える: self, state
    /// - 失敗: 変えうる self, state — 途中で止まった展開は続けない
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self, &mut State) -> Result<Item, Stop>)]
    fn next(&mut self, state: &mut State) -> Result<Item, Stop> {
        let fatal = self.fatal;
        if let Some(place) = fatal {
            return Ok(Item { token: Token { place, ..super::NOTHING }.newline(), extra: None });
        }
        let mut read = match (self.expander.next(state), self.expander.lost) {
            (Err(_), Some(token)) => Read { token, vanished: core::mem::take(&mut self.expander.begun) },
            (read, _) => read?,
        };
        let name = if read.token.bare {
            read.token
        } else if let Some(name) = read.vanished.pop().filter(|_| read.token.ends()) {
            state.queue.push_front(read.token);
            name
        } else {
            return Ok(Item { token: read.token, extra: None });
        };
        state.report(name.place, BROKEN.0, &[BROKEN.1]);
        self.fatal = Some(name.place);
        let functional = state.macros.body(state.sources.bytes(name.text)).is_some_and(|own| own.parameters.is_some());
        let extra = if read.vanished.is_empty() { None } else { Some(if functional { FUNCTIONAL } else { BROKEN }) };
        Ok(Item { token: Token { bare: false, ..name }, extra })
    }
}

/// 式を読んでいる途中。
#[derive(Debug, Default)]
struct Parser {
    /// 積んだ記号。
    stack: Vec<Symbol>,
    /// 0 で割ったか。
    divided: bool,
}

/// 式を終わらせた字句。
#[derive(Clone, Copy, Debug)]
enum End {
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
    /// - 変える: self.stack
    /// - 失敗: 変えうる self.stack — 積んだ後に止まる
    ///
    /// 篩型で絞らない: 記号はどれでも
    #[flux_rs::spec(fn(&mut Self, Symbol, Token) -> Result<(), End>)]
    fn push(&mut self, symbol: Symbol, token: Token) -> Result<(), End> {
        self.stack.push(symbol);
        if self.stack.len() >= SYMBOLS { Err(End::Exhausted(token)) } else { Ok(()) }
    }

    /// 強さ `strength` 以上の 2 つの値の演算子を済ませる。
    ///
    /// # 契約
    /// - 後: 0 で割れば、最初の 1 回だけ位置 `last` の誤りにして、値は 0 @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 変える: self, state.errors
    ///
    /// 篩型で絞らない: 強さはどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut State, u8, Place))]
    fn reduce(&mut self, state: &mut State, strength: u8, last: Place) {
        while let Some(top) = self.stack.last_chunk() {
            let [left, pair, right] = *top;
            let (Symbol::Value(left), Symbol::Pair(pair), Symbol::Value(right)) = (left, pair, right) else { return };
            if pair.strength() < strength {
                return;
            }
            let value = pair.apply(left, right).unwrap_or_else(|| {
                if !core::mem::replace(&mut self.divided, true) {
                    state.report(last, "error X1503", &[b"division by zero in preprocessor expression"]);
                }
                0
            });
            self.replace(3, value);
        }
    }

    /// 上の `count` 個の記号を値 `value` に置き換える。
    ///
    /// # 契約
    /// - 後: 一番上が値
    /// - 変える: self.stack
    ///
    /// 篩型で絞らない: 数は積んだ数まで
    #[flux_rs::spec(fn(&mut Self, usize, u32))]
    fn replace(&mut self, count: usize, value: u32) {
        self.stack.truncate(self.stack.len().saturating_sub(count));
        self.stack.push(Symbol::Value(value));
    }

    /// 2 つの値の演算子と `?:` を全て済ませる。
    ///
    /// # 契約
    /// - 後: 上に値が 1 つ残る。`?` だけの組は残る @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 変える: self, state.errors
    ///
    /// 篩型で絞らない: 位置はどの値でも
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
    /// - 変える: self, state, reader, last
    /// - 失敗: 変えうる self, state, reader — 合わない字句までを読む
    ///
    /// 篩型で絞らない: 字句はどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut State, &mut Reader, &Item, &mut Place) -> Result<Result<bool, End>, Stop>)]
    fn operand(&mut self, state: &mut State, reader: &mut Reader, item: &Item, last: &mut Place) -> Result<Result<bool, End>, Stop> {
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
    /// - 変える: self.stack
    ///
    /// 篩型で絞らない: 引数が無い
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
    /// - 変える: state, reader, last
    /// - 失敗: 変えうる state, reader, last — 合わない字句までを読む
    ///
    /// 篩型で絞らない: 引数が無い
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
    /// - 変える: self, state.errors
    /// - 失敗: 変えうる self, state.errors — 前の演算子は済ませる
    ///
    /// 篩型で絞らない: 字句はどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut State, Token, Place) -> Result<bool, End>)]
    fn operator(&mut self, state: &mut State, token: Token, last: Place) -> Result<bool, End> {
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
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&Self) -> bool)]
    fn asked(&self) -> bool {
        let Some(top) = self.stack.last_chunk() else { return false };
        let [question, value] = *top;
        matches!((question, value), (Symbol::Question, Symbol::Value(_)))
    }
}

/// 位置 `hash` の指令の、式の後ろに字句が残っていれば誤りにする。
///
/// # 契約
/// - 後: 誤りの位置は `#`。マクロの引数の中の指令なら、残った字句 @test(sake::guests d3dpreif::the_default_host_matches_windows)
/// - 変える: state
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&mut State, Place))]
fn trailing(state: &mut State, hash: Place) {
    let queued = state.queue.pop_front();
    let next = queued.unwrap_or_else(|| state.plain());
    if !next.ends() {
        let place = if state.calling.is_empty() { hash } else { next.place };
        state.report(place, "error X1501", &[b"unexpected tokens following preprocessor directive"]);
    }
}

/// 指令の行の残りを式として読む。
///
/// # 契約
/// - 拒む: 整数の式にできない名前があれば [`Stop::Failed`]、展開が続けられなければ他の [`Stop`]
/// - 後: 式の後ろの字句は、呼ぶ側が確かめる @test(sake::guests d3dpreif::the_default_host_matches_windows)
/// - 変える: state
/// - 失敗: 変えうる state — 式の途中で止まる
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn(&mut State) -> Result<Answer, Stop>)]
pub(super) fn evaluate(state: &mut State) -> Result<Answer, Stop> {
    let before = state.aside.replace(state.calling.len());
    let answer = parse(state);
    state.aside = before;
    answer
}

/// [`evaluate`] の中身。
///
/// # 契約
/// - 拒む: [`evaluate`] と同じ
/// - 後: [`evaluate`] と同じ @test(sake::guests d3dpreif::the_default_host_matches_windows)
/// - 変える: state
/// - 失敗: 変えうる state — 式の途中で止まる
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn(&mut State) -> Result<Answer, Stop>)]
fn parse(state: &mut State) -> Result<Answer, Stop> {
    let (mut reader, mut parser) = (Reader { expander: Expander::default(), fatal: None }, Parser::default());
    reader.expander.asking = true;
    let (mut valued, mut last, hash, mut doubted) = (false, super::NOTHING.place, state.hash, false);
    let end = loop {
        let item = reader.next(state)?;
        doubted |= !valued && item.extra.is_some();
        let step = if valued { parser.operator(state, item.token, last) } else { parser.operand(state, &mut reader, &item, &mut last)? };
        match step {
            Ok(next) => valued = next,
            Err(end) => break end,
        }
        if state.sources.bytes(item.token.text) != b"defined" {
            last = item.token.place;
        }
    };
    let token = match end {
        End::Done(value, token) => {
            if reader.fatal.is_some() {
                if !token.ends() {
                    state.unexpected(&token);
                } else if doubted {
                    trailing(state, hash);
                }
                return Err(Stop::Failed);
            }
            return Ok(Answer { value: (!parser.divided).then_some(value != 0), next: Some(token) });
        }
        End::Unexpected(token) => {
            state.unexpected(&token);
            token
        }
        End::Exhausted(token) => {
            state.report(token.place, "memory exhausted", &[]);
            token
        }
    };
    if reader.fatal.is_some() {
        return Err(Stop::Failed);
    }
    if token.ends() {
        state.queue.push_back(token);
    } else {
        state.drop_line();
    }
    Ok(Answer { value: None, next: None })
}

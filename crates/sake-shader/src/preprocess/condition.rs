//! `#if` と `#elif` の式。

use sake_num::{Absent, OrAbsent as _};

use super::expand::{Expander, Read};
use super::scan;
use super::state::{State, Stop};
use super::token::{Kind, Place, Token};
mod arithmetic;
pub use arithmetic::{Pair, Sides};
use arithmetic::Single;
mod parser;
use parser::{Parser, End};

/// 積める記号の数の上限。
const SYMBOLS: usize = 9998;

/// 式の答え。
#[derive(Clone, Copy, Debug)]
pub struct Answer {
    /// 値が 0 でないか。式に誤りがあれば `None`。
    pub value: Option<bool>,
    /// 式の次の字句。式に誤りがあれば、行の終わりまで済ませてあり `None`。
    pub next: Option<Token>,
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
    /// - 失敗: 変えうる self, state — 途中で止まった展開は続けない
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

/// 位置 `hash` の指令の、式の後ろに字句が残っていれば誤りにする。
///
/// # 契約
/// - 後: 誤りの位置は `#`。マクロの引数の中の指令なら、残った字句 @test(sake::guests d3dpreif::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut State, Place))]
fn trailing(state: &mut State, hash: Place) {
    let queued = state.queue.pop_front();
    let next = queued.absent_with(Absent::Empty, || state.plain());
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
#[flux_rs::spec(fn(&mut State) -> Result<Answer, Stop>)]
pub fn evaluate(state: &mut State) -> Result<Answer, Stop> {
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

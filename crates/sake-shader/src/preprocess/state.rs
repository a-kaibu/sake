//! 前処理の状態: 開いているソース・条件の組・マクロの表・誤りの文。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::BTreeSet;
use std::collections::VecDeque;
use std::rc::Rc;

use crate::preprocess::Refusal;
use super::lexer::{Blame, Flaw, Flaws, Lexer};
use super::macros::Macros;
use super::pragma::Pragmas;
use super::scan;
use super::token::{Join, Kind, Name, Place, Sources, Text, Token};
mod reports;

/// ソースの字句を 1 つ読んでから次を読むまでに、展開で進められる回数。これを超える展開は、Windows でも終わらないか、メモリを使い切る。
const BUDGET: u32 = 1 << 21;

/// 誤りの文 1 行の、NUL までの長さの上限。
const REPORT_ROOM: usize = 4096;
/// 誤りの文の中のソースの名前の、文字の数の上限。
const NAME_ROOM: usize = 259;
/// 誤りの文の中の字句の、文字の数の上限。
const TOKEN_ROOM: usize = 255;

/// 取り込みの頼み。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Request {
    /// 書かれたとおりの名前。
    pub name: Vec<u8>,
    /// `<` と `>` で書かれたか。
    pub system: bool,
    /// 取り込む文のあるソースの、開いた順の番号。最初のソースなら `None`。
    pub parent: Option<usize>,
}

/// 前処理を続けられない理由。
#[derive(Clone, Debug)]
pub enum Stop {
    /// ソースを開かないと先へ進めない。
    Open(Request),
    /// 誤りの文を残して失敗する (E_FAIL)。
    Failed,
    /// 引数の誤りとして失敗する (E_INVALIDARG)。
    Invalid,
    /// 答えの行が長すぎて失敗する (ERROR_INSUFFICIENT_BUFFER)。
    Long,
    /// Windows の答えが決まらない。
    Refused(Refusal),
}

/// マクロの中身の字句。
#[derive(Clone, Copy, Debug)]
pub struct Part {
    /// 字句。
    pub token: Token,
    /// 引数の名前なら、その番号。
    pub parameter: Option<usize>,
}

/// マクロ。
#[derive(Debug)]
pub struct Macro {
    /// 引数の数。引数の無いマクロなら `None`。
    pub parameters: Option<usize>,
    /// 中身。
    pub body: Vec<Part>,
}

/// 条件の組。
#[derive(Clone, Copy, Debug)]
pub struct Group {
    /// 今までに真の枝があったか。
    pub taken: bool,
    /// `#else` を過ぎたか。
    pub last: bool,
}

/// 文字を全て切った字句。
#[derive(Debug)]
pub struct Cut {
    /// 字句。
    pub tokens: Vec<Token>,
    /// 終わりの位置。
    pub end: Place,
    /// 字句の誤りがあったか。
    pub flawed: bool,
}

/// 開いているソース。
#[derive(Debug)]
pub struct File {
    /// 字句の切り出し。
    pub lexer: Lexer,
    /// 開いたときの条件の組の数。
    pub base: usize,
    /// 開いた順の番号。最初のソースなら `None`。
    pub opened: Option<usize>,
}

/// 警告の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warnings {
    /// 警告として書く。
    Plain,
    /// 誤りにする。まだ書いていない。
    Strict,
    /// 誤りにして、そのことをもう書いた。
    Raised,
}

/// 誤りと警告の行の、ソースの名前の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub enum Naming {
    /// ASCII でない字を `?` にする (呼ぶ側が名前を渡す関数)。
    Ascii,
    /// そのまま (D3DCompileFromFile)。
    Whole,
}

/// 前処理の状態。
#[derive(Debug)]
pub struct State {
    /// 文字の置き場。
    pub sources: Sources,
    /// 最初のソース。
    pub main: File,
    /// 取り込んで開いているソース。
    pub included: Vec<File>,
    /// 条件の組。
    pub groups: Vec<Group>,
    /// 偽の枝を読み飛ばしているなら、その中の `#if` の深さ。
    pub skip: Option<u32>,
    /// 行の終わりの後ろに、まだ字句を渡していないか (`#` が指令になる)。
    pub fresh: bool,
    /// 先に渡す字句。
    pub queue: VecDeque<Token>,
    /// マクロの表。
    pub macros: Macros,
    /// 引数を集めているマクロの名前。
    pub calling: Vec<Text>,
    /// 誤りと警告と `#pragma message` の文。
    pub errors: Vec<u8>,
    /// 警告の扱い。
    pub warnings: Warnings,
    /// 空のソースも取り込めるか (翻訳する関数は取り込み、D3DPreprocess は断る)。
    pub hollow: bool,
    /// 誤りと警告の行の、ソースの名前の書き方。
    pub naming: Naming,
    /// 誤りを書いた。
    pub wrong: bool,
    /// `#pragma` で溜まったもの。
    pub pragmas: Pragmas,
    /// 閉じたソースの、閉じた順の番号。
    pub closed: Vec<usize>,
    /// 取り込んだ数。
    pub opened: usize,
    /// 取り込んだソースの中身。開けなかったものは `None`。
    pub given: Vec<Option<Rc<[u8]>>>,
    /// 取り込みを頼めるか。
    pub handler: bool,
    /// 重なった指令の深さ。
    pub nested: u32,
    /// 最後の指令の `#` の位置。
    pub hash: Place,
    /// 指令の行を、マクロを展開して読んでいるなら、その前から集めている呼び出しの数。その間は、行の引数の外の終わりで、閉じていない `#if` を誤りにしない。
    pub aside: Option<usize>,
    /// 次にソースの字句を読むまでに、展開で進められる残りの回数。
    budget: u32,
}

impl State {
    /// 中身 `main` を名前 `name` のソースとして読み始める状態。
    #[must_use]
    pub fn new(main: Rc<[u8]>, name: &[u8], given: Vec<Option<Rc<[u8]>>>, handler: bool) -> Self {
        let mut sources = Sources::new();
        let (source, name) = (sources.add(main), sources.enrolled(name));
        Self {
            sources,
            main: File { lexer: Lexer::new(source, name, Blame::Start), base: 0, opened: None },
            included: Vec::new(),
            groups: Vec::new(),
            skip: None,
            fresh: true,
            queue: VecDeque::new(),
            macros: Macros::default(),
            calling: Vec::new(),
            errors: Vec::new(),
            warnings: Warnings::Plain,
            hollow: false,
            naming: Naming::Ascii,
            wrong: false,
            pragmas: Pragmas::default(),
            closed: Vec::new(),
            opened: 0,
            given,
            handler,
            nested: 0,
            hash: super::NOTHING.place,
            aside: None,
            budget: BUDGET,
        }
    }

    /// 今読んでいるソース。
    #[must_use]
    pub fn file(&self) -> &File {
        self.included.last().absent(Absent::Empty, &self.main)
    }

    /// 今読んでいるソースの字句の切り出し。
    #[flux_rs::spec(fn(&mut Self) -> &mut Lexer)]
    pub fn lexer(&mut self) -> &mut Lexer {
        &mut self.included.last_mut().absent(Absent::Empty, &mut self.main).lexer
    }

    /// 字句を 1 つ読む分だけ、残りの回数を減らす。
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    pub(super) fn spend(&mut self) -> Result<(), Stop> {
        self.budget = self.budget.checked_sub(1).ok_or(Stop::Refused(Refusal::EndlessMacro))?;
        Ok(())
    }

    /// `#ifdef` と `defined` で、名前 `name` のマクロがあるとみなすか。
    ///
    /// # 契約
    /// - 拒む: マクロが多すぎれば [`Stop::Refused`]
    /// - 後: 定めてあっても、[`State::endless`] なら無いとみなす @test(sake::guests d3dpreself::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — たどった分だけ残りの回数が減る
    #[flux_rs::spec(fn(&mut Self, Text) -> Result<bool, Stop>)]
    pub(super) fn defined(&mut self, name: Text) -> Result<bool, Stop> {
        Ok(self.macros.body(self.sources.bytes(name)).is_some() && !self.endless(name)?)
    }

    /// 文字 `bytes` を、種類 `kind` の 1 つの字句にする。
    #[flux_rs::spec(fn(&mut Self, &[u8], Kind, Place) -> Token)]
    pub fn made(&mut self, bytes: &[u8], kind: Kind, place: Place) -> Token {
        let source = self.sources.add(super::token::sealed(bytes));
        let text = Text { source, start: 0, end: self.sources.size(source) };
        Token { kind, text, place, join: Join::Expanded, bare: false }
    }

    /// 決まったマクロ `__LINE__` と `__FILE__` の値。
    ///
    /// # 契約
    /// - 拒む: 他の名前なら `None`
    /// - 後: 今読んでいる行と、今のソースの名前の文字列。文字列は名前の種類の字句になる @test(sake::guests d3dpremix::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Token) -> Option<Token>)]
    pub(super) fn builtin(&mut self, token: &Token) -> Option<Token> {
        let (line, name) = (self.file().lexer.line, self.file().lexer.name);
        match self.sources.bytes(token.text) {
            b"__LINE__" => Some(self.made(line.to_string().as_bytes(), Kind::Integer, token.place)),
            b"__FILE__" => {
                let text = super::print::literal(self.sources.named(name));
                Some(self.made(&text, Kind::Word, token.place))
            }
            _ => None,
        }
    }
}

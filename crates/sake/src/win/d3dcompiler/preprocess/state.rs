//! 前処理の状態: 開いているソース・条件の組・マクロの表・誤りの文。

use std::collections::VecDeque;
use sake_ordered::BTreeSet;
use std::rc::Rc;

use super::super::cases::D3dcompilerCase;
use super::lexer::{Blame, Flaw, Flaws, Lexer};
use super::macros::Macros;
use super::pragma::Pragmas;
use super::scan;
use super::token::{Join, Kind, Name, Place, Sources, Text, Token};

/// ソースの字句を 1 つ読んでから次を読むまでに、展開で進められる回数。これを超える展開は、Windows でも終わらないか、メモリを使い切る。
const BUDGET: u32 = 1 << 21;

/// 誤りの文 1 行の、NUL までの長さの上限。
const REPORT_ROOM: usize = 4096;
/// 誤りの文の中のソースの名前の、文字の数の上限。
const NAME_ROOM: usize = 259;
/// 誤りの文の中の字句の、文字の数の上限。
const TOKEN_ROOM: usize = 255;

/// 取り込みの頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in super::super) struct Request {
    /// 書かれたとおりの名前。
    pub(in super::super) name: Vec<u8>,
    /// `<` と `>` で書かれたか。
    pub(in super::super) system: bool,
    /// 取り込む文のあるソースの、開いた順の番号。最初のソースなら `None`。
    pub(in super::super) parent: Option<usize>,
}

/// 前処理を続けられない理由。
#[derive(Clone, Debug)]
pub(super) enum Stop {
    /// ソースを開かないと先へ進めない。
    Open(Request),
    /// 誤りの文を残して失敗する (E_FAIL)。
    Failed,
    /// 引数の誤りとして失敗する (E_INVALIDARG)。
    Invalid,
    /// 答えの行が長すぎて失敗する (ERROR_INSUFFICIENT_BUFFER)。
    Long,
    /// Windows の答えが決まらない。
    Refused(D3dcompilerCase),
}

/// マクロの中身の字句。
#[derive(Clone, Copy, Debug)]
pub(super) struct Part {
    /// 字句。
    pub(super) token: Token,
    /// 引数の名前なら、その番号。
    pub(super) parameter: Option<usize>,
}

/// マクロ。
#[derive(Debug)]
pub(super) struct Macro {
    /// 引数の数。引数の無いマクロなら `None`。
    pub(super) parameters: Option<usize>,
    /// 中身。
    pub(super) body: Vec<Part>,
}

/// 条件の組。
#[derive(Clone, Copy, Debug)]
pub(super) struct Group {
    /// 今までに真の枝があったか。
    pub(super) taken: bool,
    /// `#else` を過ぎたか。
    pub(super) last: bool,
}

/// 文字を全て切った字句。
#[derive(Debug)]
pub(super) struct Cut {
    /// 字句。
    pub(super) tokens: Vec<Token>,
    /// 終わりの位置。
    pub(super) end: Place,
    /// 字句の誤りがあったか。
    pub(super) flawed: bool,
}

/// 開いているソース。
#[derive(Debug)]
pub(super) struct File {
    /// 字句の切り出し。
    pub(super) lexer: Lexer,
    /// 開いたときの条件の組の数。
    pub(super) base: usize,
    /// 開いた順の番号。最初のソースなら `None`。
    pub(super) opened: Option<usize>,
}

/// 前処理の状態。
#[derive(Debug)]
pub(super) struct State {
    /// 文字の置き場。
    pub(super) sources: Sources,
    /// 最初のソース。
    pub(super) main: File,
    /// 取り込んで開いているソース。
    pub(super) included: Vec<File>,
    /// 条件の組。
    pub(super) groups: Vec<Group>,
    /// 偽の枝を読み飛ばしているなら、その中の `#if` の深さ。
    pub(super) skip: Option<u32>,
    /// 行の終わりの後ろに、まだ字句を渡していないか (`#` が指令になる)。
    pub(super) fresh: bool,
    /// 先に渡す字句。
    pub(super) queue: VecDeque<Token>,
    /// マクロの表。
    pub(super) macros: Macros,
    /// 引数を集めているマクロの名前。
    pub(super) calling: Vec<Text>,
    /// 誤りと警告と `#pragma message` の文。
    pub(super) errors: Vec<u8>,
    /// `#pragma` で溜まったもの。
    pub(super) pragmas: Pragmas,
    /// 閉じたソースの、閉じた順の番号。
    pub(super) closed: Vec<usize>,
    /// 取り込んだ数。
    pub(super) opened: usize,
    /// 取り込んだソースの中身。開けなかったものは `None`。
    pub(super) given: Vec<Option<Rc<[u8]>>>,
    /// 取り込みを頼めるか。
    pub(super) handler: bool,
    /// 重なった指令の深さ。
    pub(super) nested: u32,
    /// 最後の指令の `#` の位置。
    pub(super) hash: Place,
    /// 指令の行を、マクロを展開して読んでいるなら、その前から集めている呼び出しの数。その間は、行の引数の外の終わりで、閉じていない `#if` を誤りにしない。
    pub(super) aside: Option<usize>,
    /// 次にソースの字句を読むまでに、展開で進められる残りの回数。
    budget: u32,
}

impl State {
    /// 中身 `main` を名前 `name` のソースとして読み始める状態。
    ///
    /// # 契約
    /// - 後: 何も読んでいない
    ///
    /// 篩型で絞らない: 中身も名前もどの値でも
    #[flux_rs::spec(fn(Rc<[u8]>, &[u8], Vec<Option<Rc<[u8]>>>, bool) -> Self)]
    pub(super) fn new(main: Rc<[u8]>, name: &[u8], given: Vec<Option<Rc<[u8]>>>, handler: bool) -> Self {
        let mut sources = Sources::new();
        let (source, name) = (sources.add(main), sources.name(name));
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
    ///
    /// # 契約
    /// - 後: 最後に取り込んだものか、最初のソース
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&Self) -> &File)]
    pub(super) fn file(&self) -> &File {
        self.included.last().unwrap_or(&self.main)
    }

    /// 今読んでいるソースの字句の切り出し。
    ///
    /// # 契約
    /// - 後: [`State::file`] のもの
    /// - 変える: self
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self) -> &mut Lexer)]
    pub(super) fn lexer(&mut self) -> &mut Lexer {
        &mut self.included.last_mut().unwrap_or(&mut self.main).lexer
    }

    /// 字句を 1 つ読む分だけ、残りの回数を減らす。
    ///
    /// # 契約
    /// - 拒む: 上限に達したら [`Stop::Refused`]
    /// - 後: 残りが 1 減る
    /// - 変える: self.budget
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    pub(super) fn spend(&mut self) -> Result<(), Stop> {
        self.budget = self.budget.checked_sub(1).ok_or(Stop::Refused(D3dcompilerCase::EndlessMacro))?;
        Ok(())
    }

    /// `#ifdef` と `defined` で、名前 `name` のマクロがあるとみなすか。
    ///
    /// # 契約
    /// - 拒む: マクロが多すぎれば [`Stop::Refused`]
    /// - 後: 定めてあっても、[`State::endless`] なら無いとみなす @test(sake::guests d3dpreself::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — たどった分だけ残りの回数が減る
    ///
    /// 篩型で絞らない: 名前はどの値でも
    #[flux_rs::spec(fn(&mut Self, Text) -> Result<bool, Stop>)]
    pub(super) fn defined(&mut self, name: Text) -> Result<bool, Stop> {
        Ok(self.macros.body(self.sources.bytes(name)).is_some() && !self.endless(name)?)
    }

    /// 名前 `name` のマクロの展開が、中身の名前をたどって同じ名前に戻るか。
    ///
    /// # 契約
    /// - 拒む: マクロが多すぎれば [`Stop::Refused`]
    /// - 後: 引数の名前も、`(` が続くかも区別せずにたどる @test(sake::guests d3dpreself::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — たどった分だけ残りの回数が減る
    ///
    /// 篩型で絞らない: 名前はどの値でも
    #[flux_rs::spec(fn(&mut Self, Text) -> Result<bool, Stop>)]
    pub(super) fn endless(&mut self, name: Text) -> Result<bool, Stop> {
        let mut path: Vec<(Vec<u8>, Rc<Macro>, usize)> = Vec::new();
        let mut done: BTreeSet<Vec<u8>> = BTreeSet::new();
        let mut next = Some(name);
        loop {
            self.spend()?;
            if let Some(key) = next.take().map(|name| self.sources.bytes(name)) {
                if path.iter().any(|(own, ..)| own == key) {
                    return Ok(true);
                }
                if let Some(target) = self.macros.body(key).filter(|_| !done.contains(key)) {
                    path.push((key.to_vec(), Rc::clone(target), 0));
                }
            }
            let Some((key, target, at)) = path.last_mut() else { return Ok(false) };
            if let Some(part) = target.body.get(*at) {
                *at = at.saturating_add(1);
                next = (part.token.kind == Kind::Word).then_some(part.token.text);
            } else {
                done.insert(core::mem::take(key));
                path.pop();
            }
        }
    }

    /// 位置 `place` の文 `text` を、種類 `class` の誤りとして足す。
    ///
    /// # 契約
    /// - 後: 名前 (ASCII でない字は `?`) と `(行,桁-終わりの桁)` と文の 1 行。終わりの桁は、同じ行で違う桁のときだけ書く。長すぎれば、決まった文に置き換える @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self.errors
    ///
    /// 篩型で絞らない: 位置も文もどの値でも
    #[flux_rs::spec(fn(&mut Self, Place, &str, &[&[u8]]))]
    pub(super) fn report(&mut self, place: Place, class: &str, text: &[&[u8]]) {
        let name = self.sources.named(place.name).iter().take(NAME_ROOM).map(|&byte| if byte.is_ascii() { byte } else { b'?' });
        let mut line: Vec<u8> = name.collect();
        let end = if place.last_line == place.line && place.last != place.first { format!("-{}", place.last) } else { String::new() };
        line.extend_from_slice(format!("({},{}{end}): {class}", place.line, place.first).as_bytes());
        if !text.is_empty() {
            line.extend_from_slice(b": ");
        }
        for part in text {
            line.extend_from_slice(part);
        }
        line.push(b'\n');
        if line.len() < REPORT_ROOM {
            self.errors.extend(line);
        } else if class.starts_with("warning") {
            self.errors.extend_from_slice(b"Unable to create warning string");
        } else {
            self.errors.extend_from_slice(b"Error creating error string");
        }
    }

    /// 字句 `token` を、ここに来ないものとして誤りに足す。
    ///
    /// # 契約
    /// - 後: 種類ごとの X1500 の文。長い字句は途中で切る @test(sake::guests d3dpretok::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 字句はどの値でも
    #[flux_rs::spec(fn(&mut Self, &Token))]
    pub(super) fn unexpected(&mut self, token: &Token) {
        let bytes = self.sources.bytes(token.text);
        let mut what = match token.kind {
            Kind::Word | Kind::Mark => [b"token '", bytes, b"'"].concat(),
            Kind::Quote => b"token '''".to_vec(),
            Kind::String => b"string constant".to_vec(),
            Kind::Integer => format!("integer '{}'", super::number::integer(&scan::value(bytes))).into_bytes(),
            Kind::Float => [b"float '", super::number::float(bytes).as_bytes(), b"'"].concat(),
            Kind::Newline => b"end of line".to_vec(),
            Kind::End => b"end of file".to_vec(),
        };
        what.truncate(TOKEN_ROOM);
        self.report(token.place, "error X1500", &[b"syntax error : unexpected ", &what]);
    }

    /// 字句の誤り `flaws` を文にする。
    ///
    /// # 契約
    /// - 後: 誤りごとの 1 行 @test(sake::guests d3dpretok::the_default_host_matches_windows)
    /// - 変える: self.errors
    ///
    /// 篩型で絞らない: 誤りはどの値でも
    #[flux_rs::spec(fn(&mut Self, Flaws))]
    fn flaws(&mut self, flaws: Flaws) {
        for (flaw, place) in flaws {
            let (class, text): (&str, &[u8]) = match flaw {
                Flaw::Comment => ("error X1001", b"comment continues past end of file"),
                Flaw::Hex => ("error X1002", b"hex value truncated to 64 bits"),
                Flaw::Octal => ("error X1003", b"octal value truncated to 64 bits"),
                Flaw::Decimal => ("error X1004", b"decimal value truncated to 64 bits"),
                Flaw::Line => ("error X1005", b"string continues past end of line"),
                Flaw::File => ("error X1006", b"string continues past end of file"),
                Flaw::Character => ("error X1007", b"character continues past end of file"),
            };
            self.report(place, class, &[text]);
        }
    }

    /// 今のソースの次の字句。指令もマクロも見ない。
    ///
    /// # 契約
    /// - 後: 字句の誤りは文にする @test(sake::guests d3dpretok::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self) -> Token)]
    pub(super) fn plain(&mut self) -> Token {
        let mut flaws = Flaws::new();
        let token = self.included.last_mut().unwrap_or(&mut self.main).lexer.next(&self.sources, &mut flaws);
        self.flaws(flaws);
        self.budget = BUDGET;
        token
    }

    /// 取り込む名前か、`"` の名前を読む。
    ///
    /// # 契約
    /// - 拒む: 引用符で始まらなければ `None`
    /// - 後: [`Lexer::path`] の答え。字句の誤りは文にする @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self, bool) -> Option<(Token, bool)>)]
    pub(super) fn path(&mut self, angled: bool) -> Option<(Token, bool)> {
        let mut flaws = Flaws::new();
        let path = self.included.last_mut().unwrap_or(&mut self.main).lexer.path(&self.sources, &mut flaws, angled);
        self.flaws(flaws);
        path
    }

    /// 行の残りを、注釈も文字列も見ずに読み飛ばす。
    ///
    /// # 契約
    /// - 後: 次の字句は行の終わりかソースの終わり。読んだ文字を返す @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self) -> Vec<u8>)]
    pub(super) fn drop_line(&mut self) -> Vec<u8> {
        self.included.last_mut().unwrap_or(&mut self.main).lexer.skip_line(&self.sources)
    }

    /// 文字 `bytes` を新しい置き場にして、全ての字句に切る。
    ///
    /// # 契約
    /// - 後: 字句の誤りは位置 `place` の文にする @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&mut Self, &[u8], Blame, Name) -> Cut)]
    pub(super) fn cut(&mut self, bytes: &[u8], blame: Blame, name: Name) -> Cut {
        let source = self.sources.add(super::token::sealed(bytes));
        let (mut lexer, mut flaws, mut tokens) = (Lexer::new(source, name, blame), Flaws::new(), Vec::new());
        loop {
            let token = lexer.next(&self.sources, &mut flaws);
            if matches!(token.kind, Kind::End | Kind::Newline) {
                let flawed = !flaws.is_empty();
                self.flaws(flaws);
                return Cut { tokens, end: token.place, flawed };
            }
            tokens.push(token);
        }
    }

    /// 文字 `bytes` を新しい置き場にして、最初の字句だけを切る。
    ///
    /// # 契約
    /// - 後: 残りの文字は捨てる。最初の字句の誤りは位置 `place` の文にする @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&mut Self, &[u8], Place) -> Token)]
    pub(super) fn first(&mut self, bytes: &[u8], place: Place) -> Token {
        let source = self.sources.add(super::token::sealed(bytes));
        let mut flaws = Flaws::new();
        let token = Lexer::new(source, place.name, Blame::Fixed(place)).next(&self.sources, &mut flaws);
        self.flaws(flaws);
        token
    }

    /// 文字 `bytes` を、種類 `kind` の 1 つの字句にする。
    ///
    /// # 契約
    /// - 後: 位置 `place` にある、展開でできた字句
    /// - 変える: self.sources
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&mut Self, &[u8], Kind, Place) -> Token)]
    pub(super) fn made(&mut self, bytes: &[u8], kind: Kind, place: Place) -> Token {
        let source = self.sources.add(super::token::sealed(bytes));
        let text = Text { source, start: 0, end: self.sources.size(source) };
        Token { kind, text, place, join: Join::Expanded, bare: false }
    }

    /// 決まったマクロ `__LINE__` と `__FILE__` の値。
    ///
    /// # 契約
    /// - 拒む: 他の名前なら `None`
    /// - 後: 今読んでいる行と、今のソースの名前の文字列。文字列は名前の種類の字句になる @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self.sources
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 字句はどの値でも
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

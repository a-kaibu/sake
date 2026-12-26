//! 前処理の字句: 文字の置き場と、位置と、字句の種類。

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_ordered::BTreeMap;
use std::rc::Rc;

use crate::preprocess::Refusal;
use super::state::Stop;

/// 文字の置き場の中の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Text {
    /// 置き場の番号。
    pub source: u32,
    /// 先頭。
    pub start: u32,
    /// 終わり (含まない)。
    pub end: u32,
}

/// ソースの名前の番号。同じ中身の名前は同じ番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Name(u32);

/// 源の中の、行と列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// 行。
    pub line: u32,
    /// 列。
    pub column: u32,
}

/// 読んでいる所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Here {
    /// 源の番号。
    pub source: u32,
    /// 源の中の位置。
    pub at: u32,
}

/// 字句の位置。行も桁も 1 から数える。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// ソースの名前。
    pub name: Name,
    /// 先頭の行。
    pub line: u32,
    /// 先頭の桁。
    pub first: u32,
    /// 終わりの行。
    pub last_line: u32,
    /// 終わりの桁。
    pub last: u32,
}

/// 字句の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 名前。
    Word,
    /// 整数 (`'a'` も)。
    Integer,
    /// 小数。
    Float,
    /// 文字列。
    String,
    /// 逆斜線のある文字の値 (`'\n'`)。
    Quote,
    /// 記号と、他のどれでもない 1 バイト。
    Mark,
    /// 行の終わり。
    Newline,
    /// ソースの終わり。
    End,
}

/// 前の字句との間。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    /// 続けて書いてある。
    Tight,
    /// 空白か注釈か行の終わりがある。
    Spaced,
    /// マクロを展開してできた。
    Expanded,
}

/// 字句。
#[derive(Clone, Copy, Debug)]
pub struct Token {
    /// 種類。
    pub kind: Kind,
    /// 文字。
    pub text: Text,
    /// 位置。
    pub place: Place,
    /// 前の字句との間。
    pub join: Join,
    /// 引数の無いまま残った、引数のあるマクロの名前か。
    pub bare: bool,
}

/// 文字の置き場と、ソースの名前。
#[derive(Debug)]
pub struct Sources {
    /// 文字の置き場。どれも最後に、中身に数えない 0 が 1 つ付く。
    texts: Vec<Rc<[u8]>>,
    /// ソースの名前。
    names: Vec<Vec<u8>>,
    /// `#line` で付けた名前。
    renamed: BTreeMap<Vec<u8>, Name>,
}

/// `bytes` の後ろに、置き場の終わりの印の 0 を付ける。
///
/// # 契約
/// - 後: `bytes` と 0 の 1 バイト @kani(d3dcompiler_preprocess_sealed)
///
/// 篩型で絞らない: 中身はどの値でも (写すだけ)
#[must_use]
pub fn sealed(bytes: &[u8]) -> Rc<[u8]> {
    bytes.iter().copied().chain([0]).collect()
}

impl Name {
    /// 最初に置いた名前。
    pub const FIRST: Self = Self(0);
}

impl Place {
    /// 1 字分の位置。
    #[must_use]
    pub const fn point(name: Name, Spot { line, column }: Spot) -> Self {
        Self { name, line, first: column, last_line: line, last: column }
    }
}

impl Sources {
    /// 空の置き場。
    pub const fn new() -> Self {
        Self { texts: Vec::new(), names: Vec::new(), renamed: BTreeMap::new() }
    }

    /// 0 で終わる文字の並びを置く。
    #[flux_rs::spec(fn(&mut Self, Rc<[u8]>) -> u32)]
    pub fn add(&mut self, text: Rc<[u8]>) -> u32 {
        let number = u32::clamped(self.texts.len());
        self.texts.push(text);
        number
    }

    /// 名前 `name` の番号。
    ///
    /// # 契約
    /// - 後: 前の番号とは違う番号 @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self.names
    ///
    /// 篩型で絞らない: 名前はどの値でも
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Name)]
    pub fn enrolled(&mut self, name: &[u8]) -> Name {
        let number = u32::clamped(self.names.len());
        self.names.push(name.to_vec());
        Name(number)
    }

    /// `#line` で付ける名前 `name` の番号。
    ///
    /// # 契約
    /// - 後: `#line` で付けた同じ名前なら同じ番号。取り込んだソースの同じ名前とは違う番号 @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 名前はどの値でも
    #[flux_rs::spec(fn(&mut Self, Vec<u8>) -> Name)]
    pub(super) fn renamed(&mut self, name: Vec<u8>) -> Name {
        if let Some(&known) = self.renamed.get(&name) {
            return known;
        }
        let number = self.enrolled(&name);
        self.renamed.insert(name, number);
        number
    }

    /// 番号 `name` の名前。
    pub fn named(&self, name: Name) -> &[u8] {
        self.names.get(sake_mem::guest::host_len(name.0)).map(Vec::as_slice).absent(Absent::PastEnd, &[])
    }

    /// 置き場 `source` の、数えない 0 を除いた長さ。
    pub fn size(&self, source: u32) -> u32 {
        self.texts.get(sake_mem::guest::host_len(source)).and_then(|text| sake_mem::guest::len32(text.len())).map(|size| size.saturating_sub(1)).absent(Absent::PastEnd, 0)
    }

    /// 置き場 `source` の `at` からの残り。
    pub fn rest(&self, Here { source, at }: Here) -> &[u8] {
        self.bytes(Text { source, start: at, end: self.size(source) })
    }

    /// 範囲 `text` の文字。
    pub fn bytes(&self, text: Text) -> &[u8] {
        let range = sake_mem::guest::host_len(text.start)..sake_mem::guest::host_len(text.end);
        self.texts.get(sake_mem::guest::host_len(text.source)).and_then(|bytes| bytes.get(range)).absent_default(Absent::PastEnd)
    }

    /// 答えに写す範囲 `text` の文字。
    ///
    /// # 契約
    /// - 拒む: 範囲がソースの終わりを越えれば (閉じない文字列)、Windows の答えが決まらないので `Refused`
    /// - 後: 範囲のバイト列 @test(sake::guests d3dpretok::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (外を拒むのが仕事)
    pub(super) fn whole(&self, text: Text) -> Result<&[u8], Stop> {
        if text.end > self.size(text.source) { Err(Stop::Refused(Refusal::TornString)) } else { Ok(self.bytes(text)) }
    }

    /// 字句 `token` が記号 `mark` か。
    pub(super) fn is(&self, token: &Token, mark: &[u8]) -> bool {
        token.kind == Kind::Mark && self.bytes(token.text) == mark
    }
}

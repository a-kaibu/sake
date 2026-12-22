//! 前処理の字句: 文字の置き場と、位置と、字句の種類。

use std::collections::BTreeMap;
use std::rc::Rc;

use super::super::cases::D3dcompilerCase;
use super::state::Stop;

/// 文字の置き場の中の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Text {
    /// 置き場の番号。
    pub(super) source: u32,
    /// 先頭。
    pub(super) start: u32,
    /// 終わり (含まない)。
    pub(super) end: u32,
}

/// ソースの名前の番号。同じ中身の名前は同じ番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Name(u32);

/// 字句の位置。行も桁も 1 から数える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Place {
    /// ソースの名前。
    pub(super) name: Name,
    /// 先頭の行。
    pub(super) line: u32,
    /// 先頭の桁。
    pub(super) first: u32,
    /// 終わりの行。
    pub(super) last_line: u32,
    /// 終わりの桁。
    pub(super) last: u32,
}

/// 字句の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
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
pub(super) enum Join {
    /// 続けて書いてある。
    Tight,
    /// 空白か注釈か行の終わりがある。
    Spaced,
    /// マクロを展開してできた。
    Expanded,
}

/// 字句。
#[derive(Clone, Copy, Debug)]
pub(super) struct Token {
    /// 種類。
    pub(super) kind: Kind,
    /// 文字。
    pub(super) text: Text,
    /// 位置。
    pub(super) place: Place,
    /// 前の字句との間。
    pub(super) join: Join,
    /// 引数の無いまま残った、引数のあるマクロの名前か。
    pub(super) bare: bool,
}

/// 文字の置き場と、ソースの名前。
#[derive(Debug)]
pub(super) struct Sources {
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
#[flux_rs::spec(fn(&[u8]) -> Rc<[u8]>)]
pub(in super::super) fn sealed(bytes: &[u8]) -> Rc<[u8]> {
    bytes.iter().copied().chain([0]).collect()
}

impl Name {
    /// 最初に置いた名前。
    pub(super) const FIRST: Self = Self(0);
}

impl Place {
    /// 1 字分の位置。
    ///
    /// # 契約
    /// - 後: 先頭と終わりが同じ位置
    ///
    /// 篩型で絞らない: 行も桁もどの値でも (並べるだけ)
    #[flux_rs::spec(fn(Name, u32, u32) -> Self)]
    pub(super) const fn point(name: Name, line: u32, column: u32) -> Self {
        Self { name, line, first: column, last_line: line, last: column }
    }
}

impl Sources {
    /// 空の置き場。
    ///
    /// # 契約
    /// - 後: 文字も名前も無い
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn() -> Self)]
    pub(super) const fn new() -> Self {
        Self { texts: Vec::new(), names: Vec::new(), renamed: BTreeMap::new() }
    }

    /// 0 で終わる文字の並びを置く。
    ///
    /// # 契約
    /// - 後: 新しい置き場の番号
    /// - 変える: self.texts
    ///
    /// 篩型で絞らない: 中身はどの値でも (置くだけ)
    #[flux_rs::spec(fn(&mut Self, Rc<[u8]>) -> u32)]
    pub(super) fn add(&mut self, text: Rc<[u8]>) -> u32 {
        let number = crate::guest::len32(self.texts.len()).unwrap_or(u32::MAX);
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
    pub(super) fn name(&mut self, name: &[u8]) -> Name {
        let number = crate::guest::len32(self.names.len()).unwrap_or(u32::MAX);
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
        let number = self.name(&name);
        self.renamed.insert(name, number);
        number
    }

    /// 番号 `name` の名前。
    ///
    /// # 契約
    /// - 後: [`Sources::name`] に渡した中身
    ///
    /// 篩型で絞らない: 番号はこの置き場が渡したもの
    #[flux_rs::spec(fn(&Self, Name) -> &[u8])]
    pub(super) fn named(&self, name: Name) -> &[u8] {
        self.names.get(crate::guest::host_len(name.0)).map_or(&[], Vec::as_slice)
    }

    /// 置き場 `source` の、数えない 0 を除いた長さ。
    ///
    /// # 契約
    /// - 後: 終わりの 0 の前までの長さ
    ///
    /// 篩型で絞らない: 番号はこの置き場が渡したもの
    #[flux_rs::spec(fn(&Self, u32) -> u32)]
    pub(super) fn size(&self, source: u32) -> u32 {
        self.texts.get(crate::guest::host_len(source)).and_then(|text| crate::guest::len32(text.len())).map_or(0, |size| size.saturating_sub(1))
    }

    /// 置き場 `source` の `at` からの残り。
    ///
    /// # 契約
    /// - 後: 終わりの 0 の前までの残り。外なら空
    ///
    /// 篩型で絞らない: 位置はどの値でも (外を空にするのが仕事)
    #[flux_rs::spec(fn(&Self, u32, u32) -> &[u8])]
    pub(super) fn rest(&self, source: u32, at: u32) -> &[u8] {
        self.bytes(Text { source, start: at, end: self.size(source) })
    }

    /// 範囲 `text` の文字。
    ///
    /// # 契約
    /// - 後: 範囲のバイト列。外なら空
    ///
    /// 篩型で絞らない: 範囲はどの値でも (外を空にするのが仕事)
    #[flux_rs::spec(fn(&Self, Text) -> &[u8])]
    pub(super) fn bytes(&self, text: Text) -> &[u8] {
        let range = crate::guest::host_len(text.start)..crate::guest::host_len(text.end);
        self.texts.get(crate::guest::host_len(text.source)).and_then(|bytes| bytes.get(range)).unwrap_or_default()
    }

    /// 答えに写す範囲 `text` の文字。
    ///
    /// # 契約
    /// - 拒む: 範囲がソースの終わりを越えれば (閉じない文字列)、Windows の答えが決まらないので `Refused`
    /// - 後: 範囲のバイト列 @test(sake::guests d3dpretok::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (外を拒むのが仕事)
    #[flux_rs::spec(fn(&Self, Text) -> Result<&[u8], Stop>)]
    pub(super) fn whole(&self, text: Text) -> Result<&[u8], Stop> {
        if text.end > self.size(text.source) { Err(Stop::Refused(D3dcompilerCase::TornString)) } else { Ok(self.bytes(text)) }
    }

    /// 字句 `token` が記号 `mark` か。
    ///
    /// # 契約
    /// - 後: 種類が記号で、文字が同じ
    ///
    /// 篩型で絞らない: 字句はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, &Token, &[u8]) -> bool)]
    pub(super) fn is(&self, token: &Token, mark: &[u8]) -> bool {
        token.kind == Kind::Mark && self.bytes(token.text) == mark
    }
}

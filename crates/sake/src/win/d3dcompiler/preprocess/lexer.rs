//! 前処理の字句の切り出し: 空白・注釈・行のつなぎ・文字列と、位置。

use super::scan;
use super::token::{Join, Kind, Name, Place, Sources, Text, Token};
use crate::guest::len32;

/// 字句の誤り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Flaw {
    /// 注釈が閉じない。
    Comment,
    /// 16 進の値が 64 ビットを超える。
    Hex,
    /// 8 進の値が 64 ビットを超える。
    Octal,
    /// 10 進の値が 64 ビットを超える。
    Decimal,
    /// 文字列が行の終わりまで閉じない。
    Line,
    /// 文字列がソースの終わりまで閉じない。
    File,
    /// 文字がソースの終わりまで閉じない。
    Character,
}

/// 字句の誤りの位置の付け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Blame {
    /// 字句の先頭から 1 行 1 桁まで (Windows は誤りの終わりを 1 行 1 桁のままにする)。
    Start,
    /// 字句の先頭だけ。
    Point,
    /// いつも同じ位置 (貼り合わせと文字列化で作った文字)。
    Fixed(Place),
}

/// 1 つの置き場の字句を先頭から切り出すもの。
#[derive(Clone, Debug)]
pub(super) struct Lexer {
    /// 置き場。
    source: u32,
    /// 次に読む位置。
    pub(super) at: u32,
    /// 今の行の 1 桁目の位置。
    origin: u32,
    /// 今の行。
    pub(super) line: u32,
    /// ソースの名前。
    pub(super) name: Name,
    /// 最後の字句の行と、その次の桁。
    last: (u32, u32),
    /// 直前の字句が行の終わりか (続く空の行は字句にしない)。
    pub(super) quiet: bool,
    /// 次の字句の前に間があるか。
    gap: bool,
    /// 誤りの位置の付け方。
    blame: Blame,
}

/// 名前の後ろの `(` を探した答え。
#[derive(Clone, Copy, Debug)]
pub(super) enum Opening {
    /// 読んだ `(`。
    Found(Token),
    /// 後ろの行にあるので読まず、行の終わりだけを読み飛ばした。
    Below,
    /// 無い。何も読んでいない。
    Absent,
}

/// 誤りと位置を受け取るもの。
pub(super) type Flaws = Vec<(Flaw, Place)>;

impl Lexer {
    /// 今の行の番号を `line` に、名前があれば `name` に変える。
    ///
    /// # 契約
    /// - 後: 次の行の終わりの字句も、この行にある @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号も名前もどの値でも
    #[flux_rs::spec(fn(&mut Self, u32, Option<Name>))]
    pub(super) fn renumber(&mut self, line: u32, name: Option<Name>) {
        self.line = line;
        self.last.0 = line;
        self.name = name.unwrap_or(self.name);
    }

    /// 置き場 `source` を、名前 `name` のソースとして読み始める。
    ///
    /// # 契約
    /// - 後: 1 行 1 桁目から
    ///
    /// 篩型で絞らない: 番号は置き場が渡したもの
    #[flux_rs::spec(fn(u32, Name, Blame) -> Self)]
    pub(super) const fn new(source: u32, name: Name, blame: Blame) -> Self {
        Self { source, at: 0, origin: 0, line: 1, name, last: (1, 1), quiet: false, gap: false, blame }
    }

    /// 今の位置の桁。
    ///
    /// # 契約
    /// - 後: 行の先頭が 1
    ///
    /// 篩型で絞らない: 行の先頭は今の位置より後ろに来ない
    #[flux_rs::spec(fn(&Self) -> u32)]
    const fn column(&self) -> u32 {
        self.at.wrapping_sub(self.origin).wrapping_add(1)
    }

    /// 残り。
    ///
    /// # 契約
    /// - 後: 今の位置からの中身
    ///
    /// 篩型で絞らない: 位置は中身の中
    #[flux_rs::spec(fn(&Self, &Sources) -> &[u8])]
    fn rest<'a>(&self, sources: &'a Sources) -> &'a [u8] {
        sources.rest(self.source, self.at)
    }

    /// `size` バイト進む。
    ///
    /// # 契約
    /// - 後: 位置が進む
    /// - 変える: self.at
    ///
    /// 篩型で絞らない: 長さは残りの中
    #[flux_rs::spec(fn(&mut Self, usize))]
    fn skip(&mut self, size: usize) {
        self.at = self.at.saturating_add(len32(size).unwrap_or(u32::MAX));
    }

    /// `size` バイト進んで、次の行に入る。
    ///
    /// # 契約
    /// - 後: 行が 1 つ増え、桁が 1 に戻る
    /// - 変える: self
    ///
    /// 篩型で絞らない: 長さは残りの中
    #[flux_rs::spec(fn(&mut Self, usize))]
    fn wrap(&mut self, size: usize) {
        self.skip(size);
        self.line = self.line.wrapping_add(1);
        self.origin = self.at;
    }

    /// 残りの先頭の、行をつなぐ逆斜線と行の終わりの長さ。
    ///
    /// # 契約
    /// - 拒む: 行をつないでいなければ `None`
    /// - 後: 2 か 3 @test(sake::guests d3dpremix::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&[u8]) -> Option<usize>)]
    const fn splice(rest: &[u8]) -> Option<usize> {
        match rest {
            [b'\\', b'\n', ..] => Some(2),
            [b'\\', b'\r', b'\n', ..] => Some(3),
            _ => None,
        }
    }

    /// 行の終わりの前まで文字を読み飛ばし、読んだ文字のうち行のつなぎと `\r` を除いたものを返す。
    ///
    /// # 契約
    /// - 後: 注釈も文字列も見ない。行をつないでいれば続ける。次の行の終わりは今の行にあるものになる @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&mut Self, &Sources) -> Vec<u8>)]
    pub(super) fn skip_line(&mut self, sources: &Sources) -> Vec<u8> {
        let mut read = Vec::new();
        loop {
            let rest = self.rest(sources);
            if let Some(size) = Self::splice(rest) {
                self.wrap(size);
                continue;
            }
            match rest.first() {
                None | Some(b'\n') => break,
                Some(b'\r') => {}
                Some(&other) => read.push(other),
            }
            self.skip(1);
        }
        self.last = (self.line, self.column());
        read
    }

    /// 誤り `flaw` を、行 `line` の桁 `column` のものとして足す。
    ///
    /// # 契約
    /// - 後: 位置は [`Blame`] のとおり @test(sake::guests d3dpretok::the_default_host_matches_windows)
    /// - 変える: flaws
    ///
    /// 篩型で絞らない: 行も桁もどの値でも
    #[flux_rs::spec(fn(&Self, &mut Flaws, Flaw, u32, u32))]
    fn blame(&self, flaws: &mut Flaws, flaw: Flaw, line: u32, column: u32) {
        let point = Place::point(self.name, line, column);
        let place = match self.blame {
            Blame::Start => Place { last_line: 1, last: 1, ..point },
            Blame::Point => point,
            Blame::Fixed(place) => place,
        };
        flaws.push((flaw, place));
    }

    /// 空白・注釈・行のつなぎを読み飛ばす。
    ///
    /// # 契約
    /// - 後: 閉じない注釈は [`Flaw::Comment`] にして終わりまで読む。読み飛ばしたら次の字句の前に間がある @test(sake::guests d3dpretok::the_default_host_matches_windows)
    /// - 変える: self, flaws
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&mut Self, &Sources, &mut Flaws))]
    fn blank(&mut self, sources: &Sources, flaws: &mut Flaws) {
        loop {
            let rest = self.rest(sources);
            if let Some(size) = Self::splice(rest) {
                self.wrap(size);
            } else {
                match rest {
                    [b' ' | b'\t' | 11 | 12 | b'\r', ..] => self.skip(1),
                    [b'/', b'/', ..] => self.note(sources),
                    [b'/', b'*', ..] => self.comment(sources, flaws),
                    _ => return,
                }
            }
            self.gap = true;
        }
    }

    /// `//` の注釈を、行の終わりの前まで読み飛ばす。
    ///
    /// # 契約
    /// - 後: 行をつないでいれば次の行も注釈 @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&mut Self, &Sources))]
    fn note(&mut self, sources: &Sources) {
        let last = self.last;
        self.skip_line(sources);
        self.last = last;
    }

    /// `/*` の注釈を読み飛ばす。
    ///
    /// # 契約
    /// - 後: 閉じなければ、終わりの行の、最後の字句の次の桁を [`Flaw::Comment`] の位置にする @test(sake::guests d3dpretok::the_default_host_matches_windows)
    /// - 変える: self, flaws
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&mut Self, &Sources, &mut Flaws))]
    fn comment(&mut self, sources: &Sources, flaws: &mut Flaws) {
        self.skip(2);
        loop {
            match self.rest(sources) {
                [] => return self.blame(flaws, Flaw::Comment, self.line, self.last.1),
                [b'*', b'/', ..] => return self.skip(2),
                [b'\n', ..] => self.wrap(1),
                _ => self.skip(1),
            }
        }
    }

    /// 文字列を読む。
    ///
    /// # 契約
    /// - 後: 行の終わりまで閉じなければ、行の終わりも文字に含めて [`Flaw::Line`]。ソースの終わりまで閉じなければ、終わりの印の 0 も含めて [`Flaw::File`] @test(sake::guests d3dpretok::the_default_host_matches_windows)
    /// - 変える: self, flaws
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&mut Self, &Sources, &mut Flaws) -> u32)]
    fn string(&mut self, sources: &Sources, flaws: &mut Flaws) -> u32 {
        let start = self.column();
        self.skip(1);
        loop {
            let rest = self.rest(sources);
            if let Some(size) = Self::splice(rest) {
                self.wrap(size);
                continue;
            }
            match rest {
                [] => {
                    self.blame(flaws, Flaw::File, self.line, start);
                    self.skip(1);
                    return self.at;
                }
                [b'\\'] => {
                    self.blame(flaws, Flaw::File, self.line, start);
                    self.blame(flaws, Flaw::Character, self.line, start);
                    self.skip(2);
                    return self.at;
                }
                [b'\\', _, ..] => self.skip(2),
                [b'"', ..] => {
                    self.skip(1);
                    return self.at;
                }
                [b'\n', ..] => {
                    self.skip(1);
                    self.blame(flaws, Flaw::Line, self.line, start);
                    return self.at;
                }
                _ => self.skip(1),
            }
        }
    }

    /// 取り込む名前を読む。空白の後ろが `"` (`angled` なら `<` も) のときだけ読み、逆斜線は解かない。
    ///
    /// # 契約
    /// - 拒む: 引用符で始まらなければ `None` で、空白の後ろまで進む
    /// - 後: 引用符も含む位置と、中身と、`<` で始まったか。閉じなければ文字列と同じ誤り @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    /// - 変える: self, flaws
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&mut Self, &Sources, &mut Flaws, bool) -> Option<(Token, bool)>)]
    pub(super) fn path(&mut self, sources: &Sources, flaws: &mut Flaws, angled: bool) -> Option<(Token, bool)> {
        self.blank(sources, flaws);
        let (line, first) = (self.line, self.column());
        let (close, system) = match self.rest(sources) {
            [b'"', ..] => (b'"', false),
            [b'<', ..] if angled => (b'>', true),
            _ => return None,
        };
        self.skip(1);
        let start = self.at;
        let end = loop {
            let end = self.at;
            match self.rest(sources).first() {
                None => {
                    self.blame(flaws, Flaw::File, line, first);
                    self.skip(1);
                    break end;
                }
                Some(b'\n') => {
                    self.skip(1);
                    self.blame(flaws, Flaw::Line, line, first);
                    break end;
                }
                Some(&byte) => {
                    self.skip(1);
                    if byte == close {
                        break end;
                    }
                }
            }
        };
        let place = Place { name: self.name, line, first, last_line: line, last: self.column().wrapping_sub(1) };
        self.last = (line, self.column());
        self.quiet = false;
        Some((Token { kind: Kind::String, text: Text { source: self.source, start, end }, place, join: Join::Spaced, bare: false }, system))
    }

    /// 空白だけを挟んで `(` が続けば、それを読む。
    ///
    /// # 契約
    /// - 後: `(` の字句。注釈やつなぎを挟めば無い @test(sake::guests d3dpremac::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&mut Self, &Sources) -> Opening)]
    pub(super) fn open(&mut self, sources: &Sources) -> Opening {
        let rest = self.rest(sources);
        let blanks = rest.iter().take_while(|byte| matches!(byte, b' ' | b'\t' | b'\n' | 11 | 12 | b'\r')).count();
        if rest.get(blanks) != Some(&b'(') {
            return Opening::Absent;
        }
        self.gap |= blanks > 0;
        if let Some(blanks) = rest.get(..blanks).filter(|blanks| blanks.contains(&b'\n')) {
            for &blank in blanks {
                if blank == b'\n' { self.wrap(1) } else { self.skip(1) }
            }
            return Opening::Below;
        }
        self.skip(blanks);
        Opening::Found(self.take(1, Kind::Mark))
    }

    /// 次のバイトが `(` か。
    ///
    /// # 契約
    /// - 後: 空白を挟めば偽
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&Self, &Sources) -> bool)]
    pub(super) fn touches(&self, sources: &Sources) -> bool {
        self.rest(sources).first() == Some(&b'(')
    }

    /// 前の字句との間を読み終えて、次の字句のために戻す。
    ///
    /// # 契約
    /// - 後: 間があれば [`Join::Spaced`]
    /// - 変える: self.gap
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self) -> Join)]
    const fn join(&mut self) -> Join {
        if core::mem::replace(&mut self.gap, false) { Join::Spaced } else { Join::Tight }
    }

    /// 今の位置の `size` バイトを、種類 `kind` の字句にする。
    ///
    /// # 契約
    /// - 後: 位置は先頭と終わりの桁。[`Kind::Quote`] だけは先頭の 1 桁
    /// - 変える: self
    ///
    /// 篩型で絞らない: 長さは残りの中
    #[flux_rs::spec(fn(&mut Self, usize, Kind) -> Token)]
    fn take(&mut self, size: usize, kind: Kind) -> Token {
        let (start, line, first) = (self.at, self.line, self.column());
        self.skip(size);
        self.token(kind, (start, self.at), (line, first))
    }

    /// 範囲 `text` の、`from` から今の位置までの字句。
    ///
    /// # 契約
    /// - 後: 今の位置の手前を終わりの桁にする
    /// - 変える: self
    ///
    /// 篩型で絞らない: 範囲は今までに読んだもの
    #[flux_rs::spec(fn(&mut Self, Kind, (u32, u32), (u32, u32)) -> Token)]
    fn token(&mut self, kind: Kind, text: (u32, u32), from: (u32, u32)) -> Token {
        let (line, first) = from;
        self.last = (line, self.column());
        self.quiet = false;
        let last = if kind == Kind::Quote { first } else { self.column().wrapping_sub(1) };
        Token {
            kind,
            text: Text { source: self.source, start: text.0, end: text.1 },
            place: Place { name: self.name, line, first, last_line: line, last },
            join: self.join(),
            bare: false,
        }
    }

    /// 文字の無い字句。
    ///
    /// # 契約
    /// - 後: 種類と位置だけの字句
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, Kind, (u32, u32)) -> Token)]
    const fn empty(&self, kind: Kind, at: (u32, u32)) -> Token {
        Token {
            kind,
            text: Text { source: self.source, start: self.at, end: self.at },
            place: Place::point(self.name, at.0, at.1),
            join: Join::Spaced,
            bare: false,
        }
    }

    /// 最後の字句のすぐ後ろにある行の終わり。
    ///
    /// # 契約
    /// - 後: 位置は最後の字句の次の桁 @test(sake::guests d3dpremix::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&Self) -> Token)]
    pub(super) const fn newline(&self) -> Token {
        self.empty(Kind::Newline, self.last)
    }

    /// 次の字句。
    ///
    /// # 契約
    /// - 後: 行の終わりが続けば最初の 1 つだけを字句にする。ソースの終わりでは何度でも [`Kind::End`] @test(sake::guests d3dpretok::the_default_host_matches_windows)
    /// - 変える: self, flaws
    ///
    /// 篩型で絞らない: 中身はどの値でも
    #[flux_rs::spec(fn(&mut Self, &Sources, &mut Flaws) -> Token)]
    pub(super) fn next(&mut self, sources: &Sources, flaws: &mut Flaws) -> Token {
        loop {
            self.blank(sources, flaws);
            let rest = self.rest(sources);
            match rest {
                [] => return self.empty(Kind::End, (self.line, self.column())),
                [b'\n', ..] => {
                    self.wrap(1);
                    self.gap = true;
                    if !core::mem::replace(&mut self.quiet, true) {
                        return self.newline();
                    }
                }
                [b'"', ..] => {
                    let (start, from) = (self.at, (self.line, self.column()));
                    let end = self.string(sources, flaws);
                    return self.token(Kind::String, (start, end), from);
                }
                _ => {
                    let (kind, size) = scan::token(rest);
                    let value = if kind == Kind::Integer { rest.get(..size).map(scan::value) } else { None };
                    if let Some(value) = value.filter(|value| value.over) {
                        let flaw = match value.radix {
                            scan::Radix::Decimal => Flaw::Decimal,
                            scan::Radix::Hex => Flaw::Hex,
                            scan::Radix::Octal => Flaw::Octal,
                        };
                        self.blame(flaws, flaw, self.line, self.column());
                    }
                    if rest == b"'\\" {
                        self.blame(flaws, Flaw::Character, self.line, self.column());
                    }
                    return self.take(size, kind);
                }
            }
        }
    }
}

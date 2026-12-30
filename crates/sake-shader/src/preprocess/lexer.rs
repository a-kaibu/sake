//! 前処理の字句の切り出し: 空白・注釈・行のつなぎ・文字列と、位置。

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use super::scan;
use super::token::{Join, Kind, Name, Place, Sources, Text, Token};
mod space;
mod quoted;

/// 字句の誤り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flaw {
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
pub enum Blame {
    /// 字句の先頭から 1 行 1 桁まで (Windows は誤りの終わりを 1 行 1 桁のままにする)。
    Start,
    /// 字句の先頭だけ。
    Point,
    /// いつも同じ位置 (貼り合わせと文字列化で作った文字)。
    Fixed(Place),
}

/// 1 つの置き場の字句を先頭から切り出すもの。
#[derive(Debug)]
pub struct Lexer {
    /// 置き場。
    source: u32,
    /// 次に読む位置。
    pub at: u32,
    /// 今の行の 1 桁目の位置。
    origin: u32,
    /// 今の行。
    pub line: u32,
    /// ソースの名前。
    pub name: Name,
    /// 最後の字句の行と、その次の桁。
    last: (u32, u32),
    /// 直前の字句が行の終わりか (続く空の行は字句にしない)。
    pub quiet: bool,
    /// 次の字句の前に間があるか。
    gap: bool,
    /// 誤りの位置の付け方。
    blame: Blame,
}

/// 名前の後ろの `(` を探した答え。
#[derive(Clone, Copy, Debug)]
pub enum Opening {
    /// 読んだ `(`。
    Found(Token),
    /// 後ろの行にあるので読まず、行の終わりだけを読み飛ばした。
    Below,
    /// 無い。何も読んでいない。
    Absent,
}

/// 誤りと位置を受け取るもの。
pub type Flaws = Vec<(Flaw, Place)>;

impl Lexer {
    /// 今の行の番号を `line` に、名前があれば `name` に変える。
    ///
    /// # 契約
    /// - 後: 次の行の終わりの字句も、この行にある @test(sake::guests d3dpremix::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, Option<Name>))]
    pub fn renumber(&mut self, line: u32, name: Option<Name>) {
        self.line = line;
        self.last.0 = line;
        self.name = name.absent(Absent::Omitted, self.name);
    }

    /// 置き場 `source` を、名前 `name` のソースとして読み始める。
    pub const fn new(source: u32, name: Name, blame: Blame) -> Self {
        Self { source, at: 0, origin: 0, line: 1, name, last: (1, 1), quiet: false, gap: false, blame }
    }

    /// 今の位置の桁。
    const fn column(&self) -> u32 {
        self.at.wrapping_sub(self.origin).wrapping_add(1)
    }

    /// 残り。
    fn rest<'a>(&self, sources: &'a Sources) -> &'a [u8] {
        sources.rest(super::token::Here { source: self.source, at: self.at })
    }

    /// `size` バイト進む。
    #[flux_rs::spec(fn(&mut Self, usize))]
    fn skip(&mut self, size: usize) {
        self.at = self.at.saturating_add(u32::clamped(size));
    }

    /// `size` バイト進んで、次の行に入る。
    #[flux_rs::spec(fn(&mut Self, usize))]
    fn wrap(&mut self, size: usize) {
        self.skip(size);
        self.line = self.line.wrapping_add(1);
        self.origin = self.at;
    }

    /// 誤り `flaw` を、行 `line` の桁 `column` のものとして足す。
    ///
    /// # 契約
    /// - 後: 位置は [`Blame`] のとおり @test(sake::guests d3dpretok::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Flaws, Flaw, u32, u32))]
    fn blame(&self, flaws: &mut Flaws, flaw: Flaw, line: u32, column: u32) {
        let point = Place::point(self.name, super::token::Spot { line, column });
        let place = match self.blame {
            Blame::Start => Place { last_line: 1, last: 1, ..point },
            Blame::Point => point,
            Blame::Fixed(place) => place,
        };
        flaws.push((flaw, place));
    }

    /// 空白だけを挟んで `(` が続けば、それを読む。
    ///
    /// # 契約
    /// - 後: `(` の字句。注釈やつなぎを挟めば無い @test(sake::guests d3dpremac::the_default_host_matches_windows)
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
    pub(super) fn touches(&self, sources: &Sources) -> bool {
        self.rest(sources).first() == Some(&b'(')
    }

    /// 前の字句との間を読み終えて、次の字句のために戻す。
    #[flux_rs::spec(fn(&mut Self) -> Join)]
    const fn join(&mut self) -> Join {
        if core::mem::replace(&mut self.gap, false) { Join::Spaced } else { Join::Tight }
    }

    /// 今の位置の `size` バイトを、種類 `kind` の字句にする。
    #[flux_rs::spec(fn(&mut Self, usize, Kind) -> Token)]
    fn take(&mut self, size: usize, kind: Kind) -> Token {
        let (start, line, first) = (self.at, self.line, self.column());
        self.skip(size);
        self.token(kind, (start, self.at), (line, first))
    }

    /// 範囲 `text` の、`from` から今の位置までの字句。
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
    const fn empty(&self, kind: Kind, at: (u32, u32)) -> Token {
        Token {
            kind,
            text: Text { source: self.source, start: self.at, end: self.at },
            place: Place::point(self.name, super::token::Spot { line: at.0, column: at.1 }),
            join: Join::Spaced,
            bare: false,
        }
    }

    /// 最後の字句のすぐ後ろにある行の終わり。
    ///
    /// # 契約
    /// - 後: 位置は最後の字句の次の桁 @test(sake::guests d3dpremix::the_default_host_matches_windows)
    pub const fn newline(&self) -> Token {
        self.empty(Kind::Newline, self.last)
    }

    /// 次の字句。
    ///
    /// # 契約
    /// - 後: 行の終わりが続けば最初の 1 つだけを字句にする。ソースの終わりでは何度でも [`Kind::End`] @test(sake::guests d3dpretok::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Sources, &mut Flaws) -> Token)]
    pub fn next(&mut self, sources: &Sources, flaws: &mut Flaws) -> Token {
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

//! `VarParseNumFromStr` の読み方: 文字列を、十進か十六進・八進の数字の列と、何が在ったかの旗に分ける。
//!
//! 全て Windows 実機 (guest/varparse.golden・varparsefail.golden・varparseedge.golden) で測った。
//! - 始めの数字の前には、通貨の印一つ、符号か開く括弧のどちらか一つ、空白を、どの順にも置ける。
//! - 後ろには、空白、閉じる括弧、通貨の印 (何度でも)、前に符号も括弧も無ければ符号一つを置ける。
//! - コンマは始めの数字の後ならどこでも読み飛ばし、点は一つで、前か後ろに数字が要る。
//! - 置けない文字で止まる。全部を読めという旗 (NUMPRS_USE_ALL) が無ければ、そこまでで成功。
//! - 数字が無くて断る時は、読んだものの旗を書き、使った文字の数は 0。

use sake_mem::guest::host_len;

use super::Refused;
use super::digits::length;
use super::locale::{Cursor, Locale};
use super::number::{Exponent, exponent_mark, signed_exponent};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// NUMPRS_LEADING_WHITE。
pub const LEADING_WHITE: u32 = 1;
/// NUMPRS_TRAILING_WHITE。
pub const TRAILING_WHITE: u32 = 2;
/// NUMPRS_LEADING_PLUS。
pub const LEADING_PLUS: u32 = 4;
/// NUMPRS_TRAILING_PLUS。
pub const TRAILING_PLUS: u32 = 8;
/// NUMPRS_LEADING_MINUS。
pub const LEADING_MINUS: u32 = 0x10;
/// NUMPRS_TRAILING_MINUS。
pub const TRAILING_MINUS: u32 = 0x20;
/// NUMPRS_HEX_OCT。
pub const HEX_OCT: u32 = 0x40;
/// NUMPRS_PARENS。
pub const PARENS: u32 = 0x80;
/// NUMPRS_DECIMAL。
pub const DECIMAL: u32 = 0x100;
/// NUMPRS_THOUSANDS。
pub const THOUSANDS: u32 = 0x200;
/// NUMPRS_CURRENCY。
pub const CURRENCY: u32 = 0x400;
/// NUMPRS_EXPONENT。
pub const EXPONENT: u32 = 0x800;
/// NUMPRS_USE_ALL (入る旗だけ)。
pub const USE_ALL: u32 = 0x1000;
/// NUMPRS_NEG (出る旗だけ)。
pub const NEG: u32 = 0x1_0000;
/// NUMPRS_INEXACT (出る旗だけ)。
pub const INEXACT: u32 = 0x2_0000;

/// 読んだ結果。NUMPARSE の欄と、桁の入れ物に書くバイト。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    /// 成功か、断る理由。
    pub verdict: Result<(), Refused>,
    /// 桁の入れ物の先頭へ書くバイト (終わりの 0 を含む)。数字を一つも読まなければ空。
    pub digits: Vec<u8>,
    /// cDig: `digits` の終わりの 0 を除いた数 (数字が在れば 1 以上)。十六進と八進は `digits` の数。
    pub count: u32,
    /// dwOutFlags。
    pub flags: u32,
    /// cchUsed。
    pub used: u32,
    /// nBaseShift。
    pub shift: u32,
    /// nPwr10。
    pub power: i32,
    /// 十六進か八進として読んだか (Windows はこの時、最後のエラーを変えない)。
    pub radix: bool,
}

/// 入る旗と、読み進めている所。
struct Reader<'a> {
    /// 残りの文字。
    cursor: Cursor<'a>,
    /// 入る旗。
    allowed: u32,
    /// 出る旗。
    flags: u32,
}

impl Reader<'_> {
    /// 旗 `flag` が入っているか。
    const fn allows(&self, flag: u32) -> bool {
        self.allowed & flag != 0
    }

    /// 次が ASCII の `unit` で、旗 `flag` が入っていれば読み、`out` を出る旗に足す。
    #[flux_rs::spec(fn(&mut Self, u8, u32, u32) -> bool)]
    fn take(&mut self, unit: u8, flag: u32, out: u32) -> bool {
        let found = self.allows(flag) && self.cursor.ascii() == Some(unit);
        if found {
            self.cursor.step();
            self.flags |= out;
        }
        found
    }

    /// 通貨の印を読めれば読む。
    #[flux_rs::spec(fn(&mut Self) -> bool)]
    fn money(&mut self) -> bool {
        let found = self.allows(CURRENCY) && self.cursor.currency();
        if found {
            self.flags |= CURRENCY;
        }
        found
    }

    /// 数字の前の、空白・通貨の印・符号・開く括弧を読む。空白が在ったかを返す。
    #[flux_rs::spec(fn(&mut Self) -> bool)]
    fn prefix(&mut self) -> bool {
        let mut white = false;
        loop {
            let marked = self.flags & (LEADING_PLUS | LEADING_MINUS | PARENS) != 0;
            if self.allows(LEADING_WHITE) && self.cursor.blanks() {
                white = true;
            } else if (self.flags & CURRENCY != 0 || !self.money())
                && (marked || !(self.take(b'+', LEADING_PLUS, LEADING_PLUS) || self.take(b'-', LEADING_MINUS, LEADING_MINUS | NEG) || self.take(b'(', PARENS, PARENS | NEG)))
            {
                return white;
            }
        }
    }

    /// 数字の後の、空白・符号・閉じる括弧・通貨の印を読む。括弧が閉じていないかを返す。
    #[flux_rs::spec(fn(&mut Self) -> bool)]
    fn suffix(&mut self) -> bool {
        let mut open = self.flags & PARENS != 0;
        let mut signed = self.flags & (LEADING_PLUS | LEADING_MINUS | PARENS) != 0;
        loop {
            if self.allows(TRAILING_WHITE) && self.cursor.blanks() {
                self.flags |= TRAILING_WHITE;
            } else if !signed && (self.take(b'+', TRAILING_PLUS, TRAILING_PLUS) || self.take(b'-', TRAILING_MINUS, TRAILING_MINUS | NEG)) {
                signed = true;
            } else if open && self.cursor.word(")") {
                open = false;
            } else if !self.money() {
                return open;
            }
        }
    }

    /// 全部を読めという旗が在るのに、残っているか。
    const fn leftover(&self) -> bool {
        self.allows(USE_ALL) && !self.cursor.done()
    }

    /// 数字を一つも読まずに断る。使った文字の数は 0 で、出た旗は残る。
    const fn nothing(&self, white: bool, shift: u32, radix: bool) -> Parsed {
        let flags = self.flags | if white { LEADING_WHITE } else { 0 };
        Parsed { verdict: Err(Refused::Mismatch), digits: Vec::new(), count: 0, flags, used: 0, shift, power: 0, radix }
    }

    /// `&` の後の十六進か八進の数を読む。
    #[flux_rs::spec(fn(Self, usize, bool) -> Parsed)]
    fn radix(mut self, room: usize, white: bool) -> Parsed {
        let sixteen = matches!(self.cursor.ascii(), Some(b'h' | b'H'));
        if sixteen || matches!(self.cursor.ascii(), Some(b'o' | b'O')) {
            self.cursor.step();
        }
        let (base, shift) = if sixteen { (16u32, 4u32) } else { (8, 3) };
        let mut digits = Vec::new();
        let mut zeros = false;
        let mut full = false;
        while let Some(digit) = next_digit(&self.cursor, base) {
            if digits.is_empty() && digit == 0 {
                zeros = true;
            } else if digits.len() < room {
                digits.push(digit);
            } else {
                full = true;
                break;
            }
            self.cursor.step();
        }
        if digits.is_empty() && !zeros {
            return self.nothing(white, shift, true);
        }
        let used = self.cursor.read();
        if digits.is_empty() {
            digits.push(0);
        }
        self.flags |= HEX_OCT | if white { LEADING_WHITE } else { 0 };
        let count = length(&digits).cast_unsigned();
        let mut parsed = Parsed { verdict: Err(Refused::Mismatch), digits, count, flags: self.flags, used, shift, power: 0, radix: true };
        if !full {
            if self.allows(TRAILING_WHITE) && self.cursor.blanks() {
                parsed.flags |= TRAILING_WHITE;
                parsed.used = self.cursor.read();
            }
            if !self.leftover() {
                parsed.verdict = Ok(());
            }
        }
        parsed
    }

    /// 十進の数字・コンマ・点を読み、桁を `store` へ入れる。
    #[flux_rs::spec(fn(&mut Self, &mut Store) -> bool)]
    fn body(&mut self, store: &mut Store) -> bool {
        let mut any = false;
        let mut point = false;
        loop {
            if let Some(digit) = next_digit(&self.cursor, 10) {
                store.push(digit, point);
                any = true;
            } else if any && self.take(b',', THOUSANDS, THOUSANDS) {
                continue;
            } else if !point && self.cursor.ascii() == Some(b'.') && self.allows(DECIMAL) && (any || digit_after(&self.cursor)) {
                point = true;
                self.flags |= DECIMAL;
            } else {
                return any;
            }
            self.cursor.step();
        }
    }

    /// 指数を読む。指数が無ければ 0。大きすぎれば読まずに `Err`。
    #[flux_rs::spec(fn(&mut Self) -> Result<i32, Refused>)]
    fn exponent(&mut self) -> Result<i32, Refused> {
        if !self.allows(EXPONENT) || !exponent_mark(&self.cursor) {
            return Ok(0);
        }
        let mut ahead = self.cursor.clone();
        ahead.step();
        match signed_exponent(&mut ahead) {
            Exponent::Missing => Ok(0),
            Exponent::TooLong => Err(Refused::Overflow),
            Exponent::Value(value) => {
                self.cursor = ahead;
                self.flags |= EXPONENT;
                Ok(value)
            }
        }
    }
}

/// 次の文字が `base` 進の数字なら、その値。
fn next_digit(cursor: &Cursor<'_>, base: u32) -> Option<u8> {
    cursor.ascii().and_then(|unit| char::from(unit).to_digit(base)).and_then(|digit| u8::try_from(digit).ok())
}

/// 次の次の文字が十進の数字か。
fn digit_after(cursor: &Cursor<'_>) -> bool {
    let mut ahead = cursor.clone();
    ahead.step();
    next_digit(&ahead, 10).is_some()
}

/// 十進の桁の入れ物。
#[derive(Debug, Default)]
struct Store {
    /// 入る桁の数。
    room: usize,
    /// 入れた桁。
    digits: Vec<u8>,
    /// 10 の冪。
    power: i32,
    /// 整数の部分の桁を捨てたか (後の 0 も数える)。
    dropped: bool,
    /// 0 でない桁を捨てたか。
    inexact: bool,
}

impl Store {
    /// 桁 `digit` を足す。`fraction` は点の後か。
    ///
    /// # 契約
    /// - 後: 入れる数は `room` まで。先頭の 0 は入れず、点の後なら冪を下げる。入らない整数の桁は冪を上げる @kani(oleaut_parse_store)
    ///
    /// 篩型で絞らない: 冪は飽和の足し算をするだけ
    fn push(&mut self, digit: u8, fraction: bool) {
        let leading = self.digits.is_empty() && digit == 0 && (fraction || !self.dropped);
        if !leading && self.digits.len() < self.room {
            self.digits.push(digit);
        } else if !leading {
            self.inexact |= digit != 0;
            if !fraction {
                self.dropped = true;
                self.power = self.power.saturating_add(1);
            }
            return;
        }
        if fraction {
            self.power = self.power.saturating_sub(1);
        }
    }

    /// 終わりの 0 を冪へ移した時の、(書く桁, cDig, nPwr10)。
    ///
    /// # 契約
    /// - 後: 桁が無ければ 0 一つ。cDig は 1 以上で、書く桁は縮めない @kani(oleaut_parse_store)
    ///
    /// 篩型で絞らない: 冪は飽和の足し算をするだけ
    fn finish(mut self) -> (Vec<u8>, u32, i32) {
        if self.digits.is_empty() {
            self.digits.push(0);
        }
        let mut zeros = 0i32;
        // 先頭の桁は、0 でも cDig に数える。
        for &digit in self.digits.iter().skip(1).rev() {
            if digit != 0 {
                break;
            }
            zeros = zeros.saturating_add(1);
        }
        let count = length(&self.digits).saturating_sub(zeros).cast_unsigned();
        let power = self.power.saturating_add(zeros);
        (self.digits, count, power)
    }
}

/// 読み方の限り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// 許す書き方の旗 (`NUMPRS_`)。
    pub allowed: u32,
    /// 入れる桁の数。
    pub room: u32,
}

/// 文字列 `units` (始めの NUL の前まで) を、入る旗 `allowed`・入る桁の数 `room` で読む。
///
/// # 契約
/// - 拒む: 数の書き方でなければ `verdict` が DISP_E_TYPEMISMATCH、指数が大きすぎれば DISP_E_OVERFLOW
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varparse::the_default_host_matches_windows) @test(sake::guests varparsefail::the_default_host_matches_windows) @test(sake::guests varparseedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗と桁の数はどの値でも (比べるだけ)
#[must_use]
pub fn parse(units: &[u16], locale: Locale, Limits { allowed, room }: Limits) -> Parsed {
    // Windows は入る桁の数 0xFFFFFFFF を 0 と同じに扱う。
    let room = if room == u32::MAX { 0 } else { host_len(room) };
    let cursor = Cursor::new(units, locale);
    let mut reader = Reader { cursor, allowed, flags: 0 };
    let white = reader.prefix();
    if reader.flags == 0 && reader.allows(HEX_OCT) && reader.cursor.word("&") {
        return reader.radix(room, white);
    }
    let mut store = Store { room, ..Store::default() };
    if !reader.body(&mut store) {
        return reader.nothing(white, 0, false);
    }
    let exponent = reader.exponent();
    let (open, raised) = match exponent {
        Ok(raised) => (reader.suffix(), raised),
        Err(_) => (reader.flags & PARENS != 0, 0),
    };
    let verdict = if open || reader.leftover() { Err(Refused::Mismatch) } else { exponent.map(|_| ()) };
    let inexact = if store.inexact { INEXACT } else { 0 };
    let flags = reader.flags | inexact | if white { LEADING_WHITE } else { 0 };
    let (digits, count, power) = store.finish();
    let power = power.saturating_add(raised);
    Parsed { verdict, digits, count, flags, used: reader.cursor.read(), shift: 0, power, radix: false }
}

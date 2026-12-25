//! 数の文字列の読み方。
//!
//! 全て Windows 実機 (guest/vartext.golden・guest/vardec.golden・guest/varjapan.golden) で測った。
//! - 数字の前には、符号か開く括弧のどちらか一つと、通貨の印一つを、空白を挟んでどの順にも置ける。後ろには、前に無ければ符号、通貨の印、閉じる括弧を置ける。
//! - 始めの数字より後のコンマは、小数点の後でも読み飛ばす。指数は e か d で、数字のすぐ後に続く。
//! - `&H` と `&O` (`O` は省ける) は十六進と八進で、空白の他は何も付けられない。

use super::digits::{Digits, Radix, length};
use super::locale::{Cursor, Locale};
use crate::Refused;

/// 指数の、先頭の 0 を除いた桁の数の最大。
const EXPONENT_DIGITS: usize = 9;

/// 数の文字列。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Number {
    /// 十進の数。
    Digits(Digits),
    /// 十六進か八進の数。
    Radix(Radix),
}

/// 真偽の値の文字列。
///
/// # 契約
/// - 拒む: 真偽の値の綴りでなければ `None`
/// - 後: `True` と `False` は大文字と小文字を区別しない。`#TRUE#` と `#FALSE#` は大文字だけ @test(sake::guests vartext::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[must_use]
pub fn truth(units: &[u16], locale: Locale) -> Option<bool> {
    let mut cursor = Cursor::new(units, locale);
    let value = if cursor.word("#TRUE#") {
        true
    } else if cursor.word("#FALSE#") {
        false
    } else {
        match cursor.letters().as_str() {
            "true" => true,
            "false" => false,
            _ => return None,
        }
    };
    cursor.done().then_some(value)
}

/// 地方の書き方を見ずに読める文字列か。`truths` なら真偽の値の綴りも含む。
///
/// # 契約
/// - 後: 全て ASCII で、空白を除いて `&` で始まれば真 @test(sake::guests vartext::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[must_use]
pub fn bare(units: &[u16], truths: bool) -> bool {
    let mut cursor = Cursor::new(units, Locale::English);
    cursor.blanks();
    units.iter().all(|unit| *unit < 0x80) && (cursor.word("&") || (truths && truth(units, Locale::English).is_some()))
}

/// 数の文字列 `units` を読む。
///
/// # 契約
/// - 拒む: 数の書き方でなければ DISP_E_TYPEMISMATCH
/// - 後: 規則はこのファイルの先頭 @test(sake::guests vartext::the_default_host_matches_windows) @test(sake::guests vardec::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
pub fn read(units: &[u16], locale: Locale) -> Result<Number, Refused> {
    let mut cursor = Cursor::new(units, locale);
    cursor.blanks();
    if cursor.word("&") {
        let radix = radix(&mut cursor)?;
        cursor.blanks();
        return if cursor.done() { Ok(Number::Radix(radix)) } else { Err(Refused::Mismatch) };
    }
    digits(&mut cursor).map(Number::Digits)
}

/// `&` の後の十六進か八進の数を読む。
///
/// # 契約
/// - 拒む: 数字が無ければ DISP_E_TYPEMISMATCH
/// - 後: 進法の印の後の数字 @test(sake::guests vardec::the_default_host_matches_windows)
/// - 変える: cursor
/// - 失敗: 変えうる cursor — 読み進めた後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Cursor) -> Result<Radix, Refused>)]
fn radix(cursor: &mut Cursor<'_>) -> Result<Radix, Refused> {
    let sixteen = matches!(cursor.ascii(), Some(b'h' | b'H'));
    if sixteen || matches!(cursor.ascii(), Some(b'o' | b'O')) {
        cursor.step();
    }
    let (base, shift) = if sixteen { (16u32, 4u32) } else { (8, 3) };
    let digits = cursor.digits(base);
    if digits.is_empty() {
        return Err(Refused::Mismatch);
    }
    let mut bits = Some(0u64);
    let mut count = 0usize;
    for digit in digits {
        if count != 0 || digit != 0 {
            count = count.saturating_add(1);
        }
        bits = bits.filter(|&bits| bits.leading_zeros() >= shift).map(|bits| (bits << shift) | u64::from(digit));
    }
    Ok(Radix { bits, count })
}

/// 数字の前と後ろに付くもの。
#[derive(Debug, Clone, Copy, Default)]
struct Marks {
    /// 符号が在ったか。
    signed: bool,
    /// 負の符号か。
    minus: bool,
    /// 開いた括弧が在ったか。
    open: bool,
}

impl Marks {
    /// 符号を一つ読む。
    #[flux_rs::spec(fn(&mut Self, &mut Cursor) -> bool)]
    fn sign(&mut self, cursor: &mut Cursor<'_>) -> bool {
        let minus = cursor.ascii() == Some(b'-');
        if self.signed || self.open || !(minus || cursor.ascii() == Some(b'+')) {
            return false;
        }
        cursor.step();
        *self = Marks { signed: true, minus, open: false };
        true
    }

    /// 開く括弧を一つ読む。
    #[flux_rs::spec(fn(&mut Self, &mut Cursor) -> bool)]
    fn parenthesis(&mut self, cursor: &mut Cursor<'_>) -> bool {
        if self.signed || self.open || !cursor.word("(") {
            return false;
        }
        self.open = true;
        true
    }
}

/// 十進の数を読む。
///
/// # 契約
/// - 拒む: 数の書き方でなければ DISP_E_TYPEMISMATCH
/// - 後: 規則はこのファイルの先頭 @test(sake::guests vardec::the_default_host_matches_windows)
/// - 変える: cursor
/// - 失敗: 変えうる cursor — 読み進めた後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Cursor) -> Result<Digits, Refused>)]
fn digits(cursor: &mut Cursor<'_>) -> Result<Digits, Refused> {
    let mut marks = Marks::default();
    let mut currency = false;
    loop {
        if !currency && cursor.currency() {
            currency = true;
        } else if !(cursor.blanks() || marks.sign(cursor) || marks.parenthesis(cursor)) {
            break;
        }
    }
    let (digits, places) = body(cursor)?;
    let exponent = power(cursor)?.saturating_sub(places);
    let mut closed = !marks.open;
    let mut currency = false;
    while !cursor.done() {
        if !currency && cursor.currency() {
            currency = true;
        } else if !closed && cursor.word(")") {
            closed = true;
        } else if !(cursor.blanks() || marks.sign(cursor)) {
            return Err(Refused::Mismatch);
        }
    }
    if closed { Ok(Digits::new(marks.minus || marks.open, &digits, exponent)) } else { Err(Refused::Mismatch) }
}

/// 数字と小数点の列を読む。
///
/// # 契約
/// - 拒む: 数字が一つも無ければ DISP_E_TYPEMISMATCH
/// - 後: (数字の値, 小数点の後の数字の数)。始めの数字より後のコンマは読み飛ばす @test(sake::guests vardec::the_default_host_matches_windows)
/// - 変える: cursor
/// - 失敗: 変えうる cursor — 読み進めた後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Cursor) -> Result<(Vec<u8>, i32), Refused>)]
fn body(cursor: &mut Cursor<'_>) -> Result<(Vec<u8>, i32), Refused> {
    let mut digits = Vec::new();
    let mut point = false;
    let mut places = 0i32;
    loop {
        let more = cursor.digits(10);
        if point {
            places = places.saturating_add(length(&more));
        }
        digits.extend(more);
        match cursor.ascii() {
            Some(b',') if !digits.is_empty() => {}
            Some(b'.') if !point => point = true,
            _ => break,
        }
        cursor.step();
    }
    if digits.is_empty() { Err(Refused::Mismatch) } else { Ok((digits, places)) }
}

/// 指数を読む。
///
/// # 契約
/// - 拒む: e か d の後に数字が無いか、[`EXPONENT_DIGITS`] より長ければ DISP_E_TYPEMISMATCH
/// - 後: 指数。無ければ 0 @test(sake::guests vardec::the_default_host_matches_windows)
/// - 変える: cursor
/// - 失敗: 変えうる cursor — 読み進めた後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Cursor) -> Result<i32, Refused>)]
fn power(cursor: &mut Cursor<'_>) -> Result<i32, Refused> {
    if !exponent_mark(cursor) {
        return Ok(0);
    }
    cursor.step();
    match signed_exponent(cursor) {
        Exponent::Value(value) => Ok(value),
        Exponent::Missing | Exponent::TooLong => Err(Refused::Mismatch),
    }
}

/// 次が指数の印 (e か d) か。
pub(super) fn exponent_mark(cursor: &Cursor<'_>) -> bool {
    matches!(cursor.ascii(), Some(b'e' | b'E' | b'd' | b'D'))
}

/// 指数の印の後。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Exponent {
    /// 数字が無い。
    Missing,
    /// 先頭の 0 を除いた数字が [`EXPONENT_DIGITS`] より長い。
    TooLong,
    /// 指数。
    Value(i32),
}

/// 指数の印の後の、符号と数字を読む。
#[flux_rs::spec(fn(&mut Cursor) -> Exponent)]
pub(super) fn signed_exponent(cursor: &mut Cursor<'_>) -> Exponent {
    let minus = cursor.ascii() == Some(b'-');
    if minus || cursor.ascii() == Some(b'+') {
        cursor.step();
    }
    let digits = cursor.digits(10);
    if digits.is_empty() {
        return Exponent::Missing;
    }
    if digits.iter().skip_while(|&&digit| digit == 0).count() > EXPONENT_DIGITS {
        return Exponent::TooLong;
    }
    let size = digits.iter().fold(0i32, |sum, &digit| sum.saturating_mul(10).saturating_add(i32::from(digit)));
    Exponent::Value(if minus { 0i32.saturating_sub(size) } else { size })
}

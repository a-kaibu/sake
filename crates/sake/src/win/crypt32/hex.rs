//! 十六進の字の書き方・読み方 (crypt32 の CRYPT_STRING_HEX・HEXASCII・HEXADDR・HEXASCIIADDR・HEXRAW)。
//!
//! 全て Windows 実機 (guest/cryptenc.golden・guest/cryptdec.golden・guest/cryptgrid.golden・guest/cryptline.golden) で測った。
//! - 書くときは一行 16 バイトで、8 バイト目の後ろだけ空白が二つ。番地は 4 桁とタブ、字の列は 51 桁目から。
//! - 番地も字の列も無い読み方は、2 桁ずつを空白・`-`・`,` で区切っても区切らなくても読む。
//! - 番地か字の列のある読み方は行ごとに読む。バイトは 2 桁で、後ろに桁が続けばバイトでない。一行は 16 バイトまでで、16 バイトより
//!   短い行の後ろには何も続かない。番地は 4 桁以上で、前には空白とタブと CR だけが在って良い。番地だけの最後の行も読める。字の列は、
//!   その行のバイトの数までの、空白から `~` までの字。
//! - 行を終えるのは LF だけで、CR は空白と同じ。番地の在る読み方は、空の行の後ろを読まない。

use super::base64::blank;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 一行のバイトの数。
const LINE: usize = 16;
/// 番地の最も少ない桁の数。
const ADDRESS_DIGITS: usize = 4;

/// 行ごとの列の並び。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Columns {
    /// 行の始めの番地。
    pub(super) address: bool,
    /// 行の終わりの字の列。
    pub(super) units: bool,
}

/// 読んだところまでのバイトと、終わりまで読めたか。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Read {
    pub(super) bytes: Vec<u8>,
    pub(super) whole: bool,
}

/// 下位の 4 ビット `nibble` の小文字の桁。
///
/// # 契約
/// - 後: 0 から 9 は `0`-`9`、10 から 15 は `a`-`f` @kani(crypt_hex_digits)
///
/// 篩型で絞らない: 上位のビットは見ない
#[flux_rs::spec(fn(u8) -> u8)]
const fn digit(nibble: u8) -> u8 {
    let low = nibble & 0x0F;
    low.saturating_add(if low < 10 { b'0' } else { b'a' - 10 })
}

/// バイト `byte` の二桁。
///
/// # 契約
/// - 後: 上位の桁が先。[`pair`] が元の `byte` に読み戻す @kani(crypt_hex_digits)
///
/// 篩型で絞らない: バイトはどの値でも (桁に分けるだけ)
#[flux_rs::spec(fn(u8) -> [u8; 2])]
pub(super) const fn digits(byte: u8) -> [u8; 2] {
    [digit(byte >> 4), digit(byte)]
}

/// 桁 `unit` の値。
///
/// # 契約
/// - 拒む: 十六進の桁でなければ `None`
/// - 後: 大文字と小文字を区別しない 0 から 15 @kani(crypt_hex_digits)
///
/// 篩型で絞らない: 字はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u8) -> Option<u8>)]
const fn nibble(unit: u8) -> Option<u8> {
    match unit {
        b'0'..=b'9' => Some(unit.saturating_sub(b'0')),
        b'a'..=b'f' => Some(unit.saturating_sub(b'a' - 10)),
        b'A'..=b'F' => Some(unit.saturating_sub(b'A' - 10)),
        _ => None,
    }
}

/// `text` の先頭の二桁のバイト。
///
/// # 契約
/// - 拒む: 二桁が無ければ `None`
/// - 後: 上位の桁が先のバイト @kani(crypt_hex_digits)
///
/// 篩型で絞らない: 切れ端はどの長さでも (先頭だけを見る)
#[flux_rs::spec(fn(&[u8]) -> Option<u8>)]
fn pair(text: &[u8]) -> Option<u8> {
    let high = nibble(*text.first()?)?;
    let low = nibble(*text.get(1)?)?;
    Some(high << 4 | low)
}

/// バイトの間の区切りか。
///
/// # 契約
/// - 後: [`blank`] の空白と `-` と `,` だけが真 @test(sake::guests cryptdec::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u8) -> bool)]
const fn separator(unit: u8) -> bool {
    blank(unit) || matches!(unit, b'-' | b',')
}

/// `text` の先頭から `skipped` の字を除いた残り。
///
/// # 契約
/// - 後: 先頭の字が `skipped` でない、`text` の後ろの部分 @test(the_plain_reading_takes_any_separators)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], fn(u8) -> bool) -> &[u8])]
fn past(text: &[u8], skipped: fn(u8) -> bool) -> &[u8] {
    let mut rest = text;
    while let Some((&unit, after)) = rest.split_first()
        && skipped(unit)
    {
        rest = after;
    }
    rest
}

/// 番地も字の列も無い `text` のバイト (CRYPT_STRING_HEX・CRYPT_STRING_HEXRAW)。
///
/// # 契約
/// - 後: 区切りを飛ばした二桁ずつのバイト。二桁でない所で止まれば `whole` は偽 @test(the_plain_reading_takes_any_separators) @test(sake::guests cryptgrid::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Read)]
pub(super) fn read_plain(text: &[u8]) -> Read {
    let mut bytes = Vec::with_capacity(text.len() / 2);
    let mut rest = past(text, separator);
    while let Some(byte) = pair(rest) {
        bytes.push(byte);
        rest = past(rest.get(2..).unwrap_or_default(), separator);
    }
    Read { bytes, whole: rest.is_empty() }
}

/// 行の中の空白か。
///
/// # 契約
/// - 後: 空白とタブと CR だけが真 @test(sake::guests cryptline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u8) -> bool)]
const fn in_line(unit: u8) -> bool {
    matches!(unit, b' ' | b'\t' | b'\r')
}

/// 行 `line` の番地の後ろ。
///
/// # 契約
/// - 拒む: 空白の後ろに [`ADDRESS_DIGITS`] 桁が無ければ `None`
/// - 後: 続く桁を全て除いた残り @test(sake::guests cryptline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<&[u8]>)]
fn past_address(line: &[u8]) -> Option<&[u8]> {
    let digits = past(line, in_line);
    let after = past(digits, |unit| nibble(unit).is_some());
    (digits.len().saturating_sub(after.len()) >= ADDRESS_DIGITS).then_some(after)
}

/// 行 `line` の 16 個までのバイトを `bytes` へ足し、その後ろを返す。
///
/// # 契約
/// - 後: 後ろに桁の続かない二桁を、区切りを飛ばして [`LINE`] 個まで足した @test(sake::guests cryptgrid::the_default_host_matches_windows)
/// - 変える: bytes
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], &mut Vec<u8>) -> &[u8])]
fn line_bytes<'t>(line: &'t [u8], bytes: &mut Vec<u8>) -> &'t [u8] {
    let mut rest = line;
    for _ in 0..LINE {
        let next = past(rest, separator);
        let Some(byte) = pair(next) else { break };
        if next.get(2).copied().and_then(nibble).is_some() {
            break;
        }
        bytes.push(byte);
        rest = next.get(2..).unwrap_or_default();
    }
    rest
}

/// `count` バイトの行の、バイトの後ろの区切り。[`LINE`] に足りない行は、次のバイトを探して行の終わりも越えている。
///
/// # 契約
/// - 後: [`LINE`] バイトの行は [`in_line`]、短い行は [`separator`] @test(sake::guests cryptline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(usize) -> fn(u8) -> bool)]
const fn gap(count: usize) -> fn(u8) -> bool {
    if count == LINE { in_line } else { separator }
}

/// `count` バイトの行の、バイトの後ろの字の列を除いた残り。
///
/// # 契約
/// - 後: [`gap`] と、見える字を `count` 個までと、その後ろの空白を除いた残り @test(sake::guests cryptgrid::the_default_host_matches_windows) @test(sake::guests cryptline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端と数はどの値でも (読むだけ)
#[flux_rs::spec(fn(&[u8], usize) -> &[u8])]
fn past_units(text: &[u8], count: usize) -> &[u8] {
    let units = past(text, gap(count));
    let shown = units.iter().take(count).take_while(|unit| matches!(unit, b' '..=b'~')).count();
    past(units.get(shown..).unwrap_or_default(), in_line)
}

/// 番地か字の列のある `text` のバイト (CRYPT_STRING_HEXASCII・CRYPT_STRING_HEXADDR・CRYPT_STRING_HEXASCIIADDR)。
///
/// # 契約
/// - 後: 行ごとのバイト。読めない行が在るか、バイトが一つも無ければ `whole` は偽で、読めたところまでのバイト @test(every_layout_reads_back) @test(sake::guests cryptgrid::the_default_host_matches_windows) @test(sake::guests cryptline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], Columns) -> Read)]
pub(super) fn read_columns(text: &[u8], columns: Columns) -> Read {
    let mut bytes = Vec::with_capacity(text.len() / 3);
    let mut rest = text;
    loop {
        let line = if columns.address && !past(rest, in_line).is_empty() { past_address(rest) } else { Some(rest) };
        let Some(line) = line else { return Read { bytes, whole: false } };
        if past(line, separator).is_empty() {
            return Read { whole: !bytes.is_empty(), bytes };
        }
        if !bytes.len().is_multiple_of(LINE) {
            return Read { bytes, whole: false };
        }
        match read_line(line, columns, &mut bytes) {
            Some(after) => rest = after,
            None => return Read { bytes, whole: false },
        }
    }
}

/// 番地を除いた、空でない行 `line` のバイトを `bytes` へ足し、次の行を返す。
///
/// # 契約
/// - 拒む: 前の行が バイト・字の列のどれかが読めなければ `None` (読めたバイトは足してある)
/// - 後: LF を一つ除いた残り @test(sake::guests cryptline::the_default_host_matches_windows)
/// - 変える: bytes
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], Columns, &mut Vec<u8>) -> Option<&[u8]>)]
fn read_line<'t>(line: &'t [u8], columns: Columns, bytes: &mut Vec<u8>) -> Option<&'t [u8]> {
    let before = bytes.len();
    let after = line_bytes(line, bytes);
    let count = bytes.len().saturating_sub(before);
    if count == 0 {
        return None;
    }
    let after = if columns.units { past_units(after, count) } else { past(after, gap(count)) };
    if after.is_empty() { Some(after) } else { after.strip_prefix(b"\n") }
}

/// 区切りの後ろが、二桁のバイト一つだけで終わるか (読めた HEXASCII の文字列で、次のバイトを探さなかったとき)。
///
/// # 契約
/// - 後: 先頭の区切りを除いた残りが 2 字なら真 @test(sake::guests cryptgrid::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> bool)]
pub(super) fn lone_byte(text: &[u8]) -> bool {
    past(text, separator).len() == 2
}

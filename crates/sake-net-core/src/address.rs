//! IPv4 の住所の文字列と、16 ビットのバイト順 (ws2_32 の `inet_addr`・`inet_ntoa`・`htons`)。
//!
//! 全て Windows 実機 (guest/netaddr.golden) で測った。
//! - inet_addr は 1 つから 4 つの部品を `.` で区切った住所を読む。部品は十進、`0` に数字が続けば八進、`0x`・`0X` なら
//!   十六進で、最後の部品が残りのバイトを全て持つ。住所の後は終わりか空白 (0x09-0x0D と 0x20) で、空白の後は何でも
//!   良い。前の空白は受けない。空白一つだけの文字列は 0。
//! - 部品の値は 32 ビットであふれても、一桁を足した値が前の値より小さくなったときだけ断る。小さくならなければあふれた値を
//!   使う (`0x123456789` は 0x23456789、`9999999999` は 0x540BE3FF)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// `value` の下位の 16 ビットのバイトを入れ替えた値。
///
/// # 契約
/// - 後: 下位の 2 バイトを入れ替えた 16 ビットの値 (上位の 16 ビットは答えに出ない) @kani(ws2_byte_orders)
///
/// 篩型で絞らない: 語はどの値でも (入れ替えるだけ)
#[must_use]
pub const fn swapped_short(value: u32) -> u32 {
    let [low, high, ..] = value.to_le_bytes();
    u32::from_le_bytes([high, low, 0, 0])
}

/// 部品の終わりの後に続いて良い字 (`isspace` の空白) か。
///
/// # 契約
/// - 後: 0x09 から 0x0D と 0x20 だけが真 (guest/netaddr.golden の space.after) @test(addresses_match_the_windows_grid) @kani(ws2_address_ends)
///
/// 篩型で絞らない: 字はどの値でも (比べるだけ)
const fn ends_address(unit: u8) -> bool {
    matches!(unit, 0x09..=0x0D | 0x20)
}

/// 部品 `text[at..]` の基数と、数字の始まる位置。
///
/// # 契約
/// - 後: `0x`・`0X` なら 16 とその後ろ、`0` に十進の数字が続けば 8 と `0` の後ろ、他は 10 と `at` @kani(ws2_address_field)
///
/// 篩型で絞らない: 切れ端と位置はどの値でも (外は字が無いのと同じ)
fn radix(text: &[u8], at: usize) -> (u32, usize) {
    if text.get(at) != Some(&b'0') {
        return (10, at);
    }
    match text.get(at.saturating_add(1)) {
        Some(b'x' | b'X') => (16, at.saturating_add(2)),
        Some(b'0'..=b'9') => (8, at.saturating_add(1)),
        _ => (10, at),
    }
}

/// `text[at..]` の部品の値と、その後ろの位置。
///
/// # 契約
/// - 拒む: 数字が一つも無いか、一桁を足した値が前の値より小さくなれば `None`
/// - 後: 基数の数字が続く限りを読んだ、32 ビットで折り返した値 @test(addresses_match_the_windows_grid) @kani(ws2_address_field)
///
/// 篩型で絞らない: 切れ端と位置はどの値でも (外は字が無いのと同じ)
fn field(text: &[u8], at: usize) -> Option<(u32, usize)> {
    let (base, start) = radix(text, at);
    let mut value = 0u32;
    let mut end = start;
    while let Some(digit) = text.get(end).and_then(|unit| char::from(*unit).to_digit(base)) {
        let next = value.wrapping_mul(base).wrapping_add(digit);
        if next < value {
            return None;
        }
        value = next;
        end = end.saturating_add(1);
    }
    (end != start).then_some((value, end))
}

/// `count` 個の部品 `fields` をつないだ住所 (上位のバイトが最初の部品)。
///
/// # 契約
/// - 拒む: 最後でない部品が 255 を超えるか、最後の部品が残りのバイトに収まらなければ `None`
/// - 後: 最後でない部品は一バイトずつ上から、最後の部品は残りのバイトを全て使う @kani(ws2_address_joined)
///
/// 篩型で絞らない: 部品の値と数はどれでも (収まらなければ `None`)
const fn joined(fields: [u32; 4], count: usize) -> Option<u32> {
    let [a, b, c, d] = fields;
    let (heads, tail, bits) = match count {
        1 => ([0, 0, 0], a, 32u32),
        2 => ([a, 0, 0], b, 24),
        3 => ([a, b, 0], c, 16),
        4 => ([a, b, c], d, 8),
        _ => return None,
    };
    let [first, second, third] = heads;
    if first > 0xFF || second > 0xFF || third > 0xFF || (bits < 32 && tail >> bits != 0) {
        return None;
    }
    Some(first << 24 | second << 16 | third << 8 | tail)
}

/// 文字列 `text` (終わりの 0 を含まない) の IPv4 の住所 (上位のバイトが最初の部品)。
///
/// # 契約
/// - 拒む: 住所として読めなければ `None`
/// - 後: 空白一つだけなら 0、他は `.` で区切った 1 つから 4 つの部品の [`joined`] で、後は終わりか空白 @test(addresses_match_the_windows_grid) @test(every_octet_reads_back)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[must_use]
pub fn parsed(text: &[u8]) -> Option<u32> {
    if text == b" " {
        return Some(0);
    }
    let mut fields = [0u32; 4];
    let mut count = 0usize;
    let mut at = 0usize;
    loop {
        let (value, end) = field(text, at)?;
        *fields.get_mut(count)? = value;
        count = count.saturating_add(1);
        match text.get(end) {
            Some(b'.') => at = end.saturating_add(1),
            Some(unit) if !ends_address(*unit) => return None,
            _ => return joined(fields, count),
        }
    }
}

/// 一バイト `octet` の十進の字 (百・十・一の位) と、使う桁の数。
///
/// # 契約
/// - 後: 先頭の 0 の無い十進の字が後ろの `桁の数` 個に並ぶ @kani(ws2_octet_digits)
///
/// 篩型で絞らない: バイトはどの値でも (桁に分けるだけ)
const fn octet_digits(octet: u8) -> ([u8; 3], usize) {
    let used = match octet {
        0..=9 => 1,
        10..=99 => 2,
        100..=255 => 3,
    };
    ([(octet / 100).saturating_add(b'0'), (octet / 10 % 10).saturating_add(b'0'), (octet % 10).saturating_add(b'0')], used)
}

/// 住所 `address` (下位のバイトが最初の部品) の `a.b.c.d` と終わりの 0。
///
/// # 契約
/// - 後: 四つのバイトの先頭の 0 の無い十進を `.` で区切り、終わりの 0 を足した 16 バイト以下の列 @test(every_octet_reads_back)
///
/// 篩型で絞らない: 住所はどの値でも (写すだけ)
#[must_use]
pub fn dotted(address: u32) -> Vec<u8> {
    let mut text = Vec::new();
    for octet in address.to_le_bytes() {
        if !text.is_empty() {
            text.push(b'.');
        }
        let (digits, used) = octet_digits(octet);
        text.extend(digits.iter().skip(digits.len().saturating_sub(used)));
    }
    text.push(0);
    text
}

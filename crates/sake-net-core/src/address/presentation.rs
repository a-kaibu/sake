//! 住所の文字列の表し方 (ws2_32 の `inet_pton`・`inet_ntop`・`InetPtonW`・`InetNtopW`)。
//!
//! Windows 実機 (guest/inetpton.golden) で測った。文字列は UTF-16 の単位の列で受け、`A` の関数は各バイトを単位にして渡す。

#[cfg(test)]
mod tests;

/// 住所の族とその中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binary {
    /// IPv4 の 4 バイト。
    Four([u8; 4]),
    /// IPv6 の 16 バイト。
    Six([u8; 16]),
}

/// 単位 `unit` の、基数 `base` の数字の値。
fn digit(unit: u16, base: u32) -> Option<u32> {
    char::from_u32(u32::from(unit))?.to_digit(base)
}

/// 単位 `c` と同じ単位か。
fn is(unit: u16, c: u8) -> bool {
    unit == u16::from(c)
}

/// 十進の 1 から 3 桁の 255 以下の数。
fn octet(part: &[u16]) -> Option<u8> {
    if part.is_empty() || part.len() > 3 {
        return None;
    }
    let mut value = 0u32;
    for &unit in part {
        value = value.checked_mul(10)?.checked_add(digit(unit, 10)?)?;
    }
    u8::try_from(value).ok()
}

/// `.` で区切った 4 つの十進の数。
///
/// # 契約
/// - 後: 部品が 4 つで、どれも [`octet`] として読めるときだけ `Some` @test(every_address_reads_back)
#[must_use]
pub fn four(text: &[u16]) -> Option<[u8; 4]> {
    let mut parts = text.split(|&unit| is(unit, b'.'));
    let bytes = [octet(parts.next()?)?, octet(parts.next()?)?, octet(parts.next()?)?, octet(parts.next()?)?];
    parts.next().is_none().then_some(bytes)
}

/// 1 から 4 桁の十六進の数。
fn group(part: &[u16]) -> Option<u16> {
    if part.is_empty() || part.len() > 4 {
        return None;
    }
    let mut value = 0u32;
    for &unit in part {
        value = value << 4 | digit(unit, 16)?;
    }
    u16::try_from(value).ok()
}

/// `:` で区切った 16 ビットの組の並び (空なら組は無い)。`tail` なら最後の部品は IPv4 でもよい。
fn groups(text: &[u16], tail: bool) -> Option<Vec<u16>> {
    let mut read = Vec::new();
    if text.is_empty() {
        return Some(read);
    }
    let mut parts = text.split(|&unit| is(unit, b':')).peekable();
    while let Some(part) = parts.next() {
        if tail && parts.peek().is_none() && part.iter().any(|&unit| is(unit, b'.')) {
            let [a, b, c, d] = four(part)?;
            read.push(u16::from_be_bytes([a, b]));
            read.push(u16::from_be_bytes([c, d]));
        } else {
            read.push(group(part)?);
        }
    }
    Some(read)
}

/// IPv6 の住所の文字列。`::` は一つまでで、一つ以上の 0 の組を表す。
///
/// # 契約
/// - 後: 組がちょうど 8 つになるときだけ `Some` @test(every_address_reads_back)
#[must_use]
pub fn six(text: &[u16]) -> Option<[u8; 16]> {
    let gap = text.windows(2).position(|pair| pair.iter().all(|&unit| is(unit, b':')));
    let whole = match gap {
        None => groups(text, true)?,
        Some(at) => {
            let mut head = groups(text.get(..at)?, false)?;
            let rest = groups(text.get(at.saturating_add(2)..)?, true)?;
            let zeros = 8usize.checked_sub(head.len().saturating_add(rest.len())).filter(|&zeros| zeros > 0)?;
            head.resize(head.len().saturating_add(zeros), 0);
            head.extend(rest);
            head
        }
    };
    if whole.len() != 8 {
        return None;
    }
    let mut bytes = [0u8; 16];
    for (pair, value) in bytes.chunks_mut(2).zip(whole) {
        pair.copy_from_slice(&value.to_be_bytes());
    }
    Some(bytes)
}

/// IPv4 の住所の `a.b.c.d`。
fn dots([a, b, c, d]: [u8; 4]) -> String {
    format!("{a}.{b}.{c}.{d}")
}

/// 末尾の 32 ビットを `a.b.c.d` で書く住所か: `::a.b.c.d` (上の 16 ビットが 0 でない)、`::ffff:a.b.c.d`、
/// `::ffff:0:a.b.c.d`、ISATAP (`…:0:5efe:a.b.c.d` と `…:200:5efe:a.b.c.d`)。
fn dotted_tail(parts: [u16; 8]) -> bool {
    let [a, b, c, d, e, f, g, _] = parts;
    if (e == 0 || e == 0x200) && f == 0x5efe {
        return true;
    }
    if [a, b, c, d] != [0; 4] {
        return false;
    }
    match (e, f) {
        (0, 0) => g != 0,
        (0, 0xffff) | (0xffff, 0) => true,
        _ => false,
    }
}

/// 組の並びを `:` でつなぐ。二つ以上続く 0 の組の、一番長い (同じなら左の) 並びは `::` にする。
fn joined(parts: &[u16]) -> String {
    let mut best = (0usize, 0usize);
    let mut run = (0usize, 0usize);
    for (at, &value) in parts.iter().enumerate() {
        run = match (value, run) {
            (0, (_, 0)) => (at, 1),
            (0, (from, length)) => (from, length.saturating_add(1)),
            _ => (0, 0),
        };
        if run.1 > best.1 {
            best = run;
        }
    }
    let hex = |parts: &[u16]| parts.iter().map(|value| format!("{value:x}")).collect::<Vec<_>>().join(":");
    let (from, length) = best;
    match (length >= 2, parts.get(..from), parts.get(from.saturating_add(length)..)) {
        (true, Some(head), Some(tail)) => format!("{}::{}", hex(head), hex(tail)),
        _ => hex(parts),
    }
}

/// 住所の文字列。
///
/// # 契約
/// - 後: [`four`]・[`six`] で読むと同じ住所に戻る @test(every_address_reads_back)
#[must_use]
pub fn written(address: Binary) -> String {
    let bytes = match address {
        Binary::Four(bytes) => return dots(bytes),
        Binary::Six(bytes) => bytes,
    };
    let mut parts = [0u16; 8];
    for (part, pair) in parts.iter_mut().zip(bytes.chunks(2)) {
        *part = pair.iter().fold(0, |value, &byte| value << 8 | u16::from(byte));
    }
    if !dotted_tail(parts) {
        return joined(&parts);
    }
    let [.., a, b, c, d] = bytes;
    let [first, second, third, fourth, fifth, sixth, ..] = parts;
    let head = joined(&[first, second, third, fourth, fifth, sixth]);
    let colon = if head.ends_with("::") { "" } else { ":" };
    format!("{head}{colon}{}", dots([a, b, c, d]))
}

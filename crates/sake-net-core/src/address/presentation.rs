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

/// 読んだ結果。実機は読めない文字列でも、読めた所まで出力へ書く。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    /// 出力の先頭から書くバイト。
    pub written: Vec<u8>,
    /// 文字列の全体が住所か (`inet_pton` が 1 を答える)。
    pub whole: bool,
}

impl Parsed {
    /// 何も書かない失敗。
    const fn refused(written: Vec<u8>) -> Parsed {
        Parsed { written, whole: false }
    }
}

/// `at` の単位が字 `c` か。
fn is(text: &[u16], at: usize, c: u8) -> bool {
    text.get(at) == Some(&u16::from(c))
}

/// `at` の単位の、基数 `base` の数字の値。
fn digit(text: &[u16], at: usize, base: u32) -> Option<u32> {
    char::from_u32(u32::from(*text.get(at)?))?.to_digit(base)
}

/// `at` から続く基数 `base` の数字の、数と値 (値は 32 ビットで止める)。
fn number(text: &[u16], at: usize, base: u32) -> (usize, u32) {
    let mut count = 0usize;
    let mut value = 0u32;
    while let Some(next) = digit(text, at.saturating_add(count), base) {
        value = value.saturating_mul(base).saturating_add(next);
        count = count.saturating_add(1);
    }
    (count, value)
}

/// `at` の十進の 1 から 3 桁の 255 以下の数と、その後ろの位置。`leading` でなければ、`0` の後に数字を続けない。
fn octet(text: &[u16], at: usize, leading: bool) -> Option<(u8, usize)> {
    let (count, value) = number(text, at, 10);
    if count == 0 || count > 3 || (!leading && count > 1 && is(text, at, b'0')) {
        return None;
    }
    Some((u8::try_from(value).ok()?, at.saturating_add(count)))
}

/// IPv4 の住所の文字列 (`a.b.c.d`)。4 つ目の数まで読めれば 4 バイトを書き、後に字が続けば全体は住所でない。
///
/// # 契約
/// - 後: 全体が住所なのは、`0` で始まらない 4 つの十進の数を `.` で区切った文字列だけ @test(every_address_reads_back) @test(it_reads_the_four_the_standard_library_reads)
#[must_use]
pub fn four(text: &[u16]) -> Parsed {
    let mut bytes = Vec::with_capacity(4);
    let mut at = 0usize;
    loop {
        let Some((value, end)) = octet(text, at, false) else { return Parsed::refused(Vec::new()) };
        bytes.push(value);
        if bytes.len() == 4 {
            if is(text, end, b'.') {
                return Parsed::refused(Vec::new());
            }
            return Parsed { written: bytes, whole: end == text.len() };
        }
        if !is(text, end, b'.') {
            return Parsed::refused(Vec::new());
        }
        at = end.saturating_add(1);
    }
}

/// IPv6 の住所を読んでいる途中。
struct Reading<'a> {
    text: &'a [u16],
    /// 書いたバイト。先頭の `::` は 0 の組を一つ書き、途中の `::` は位置だけを覚える (実機の書き方)。終わりに広げる。
    written: Vec<u8>,
    /// `::` の位置。
    gap: Option<usize>,
}

impl Reading<'_> {
    /// 住所の長さのうち使ったバイト: 書いたものと、途中の `::` が表す 0 の組の一つ分。
    fn used(&self) -> usize {
        let reserved = if self.gap.is_some_and(|gap| gap > 0) { 2 } else { 0 };
        self.written.len().saturating_add(reserved)
    }

    /// `::` より後の組を末尾へ寄せて、住所を終える。`end` は読み終えた位置。
    fn closed(mut self, end: usize) -> Parsed {
        if let Some(gap) = self.gap {
            let zeros = 16usize.saturating_sub(self.written.len());
            self.written.splice(gap..gap, core::iter::repeat_n(0, zeros));
        }
        Parsed { written: self.written, whole: end == self.text.len() }
    }

    /// 末尾の IPv4 (`at` から)。4 つ目の数は、住所の長さが合うときだけ書く。中の数は `0` で始まってもよい。
    fn tail(mut self, mut at: usize) -> Parsed {
        for _ in 0..3 {
            let Some((value, end)) = octet(self.text, at, true).filter(|&(_, end)| is(self.text, end, b'.')) else {
                return Parsed::refused(self.written);
            };
            self.written.push(value);
            at = end.saturating_add(1);
        }
        let Some((value, end)) = octet(self.text, at, true) else { return Parsed::refused(self.written) };
        if self.gap.is_none() && self.written.len() != 15 || self.used() >= 16 {
            return Parsed::refused(self.written);
        }
        self.written.push(value);
        self.closed(end)
    }

    /// `at` から組を読み進める。
    fn groups(mut self, mut at: usize, mut after_gap: bool) -> Parsed {
        loop {
            let (count, value) = number(self.text, at, 16);
            if count == 0 && after_gap {
                return self.closed(at);
            }
            let Some(value) = u16::try_from(value).ok().filter(|_| (1..=4).contains(&count)) else {
                return Parsed::refused(self.written);
            };
            let end = at.saturating_add(count);
            if is(self.text, end, b'.') && self.used() <= 12 {
                return self.tail(at);
            }
            let more = is(self.text, end, b':');
            if !more && self.gap.is_none() && self.written.len() != 14 {
                return Parsed::refused(self.written);
            }
            self.written.extend(value.to_be_bytes());
            let second = more && is(self.text, end.saturating_add(1), b':');
            if self.used() >= 16 || !more || (second && self.gap.is_some()) {
                return self.closed(end);
            }
            at = end.saturating_add(1);
            after_gap = second;
            if second {
                self.gap = Some(self.written.len());
                at = at.saturating_add(1);
                if self.used() >= 16 {
                    return self.closed(at);
                }
            }
        }
    }
}

/// IPv6 の住所の文字列。`::` は一つで、一つ以上の 0 の組を表す。住所を読み終えた後に字が続けば、住所は書くが全体は
/// 住所でない。
///
/// # 契約
/// - 後: 標準ライブラリの読む文字列は、全体が住所で同じ 16 バイト @test(every_address_reads_back) @test(it_reads_what_the_standard_library_reads)
/// - 後: 書くのは 16 バイト以下で、全体が住所なら 16 バイト @test(it_writes_at_most_an_address)
#[must_use]
pub fn six(text: &[u16]) -> Parsed {
    let mut reading = Reading { text, written: Vec::with_capacity(16), gap: None };
    if !is(text, 0, b':') {
        return reading.groups(0, false);
    }
    if !is(text, 1, b':') {
        return Parsed::refused(Vec::new());
    }
    reading.gap = Some(0);
    reading.written.extend([0, 0]);
    reading.groups(2, true)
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
    g != 0 && matches!((e, f), (0, 0 | 0xffff) | (0xffff, 0))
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

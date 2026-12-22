//! 前処理の字句の切れ目: 文字の並びの先頭にある 1 つの字句の長さ。

use super::token::Kind;

/// 整数の字句の値を 64 ビットに切ったときの、桁の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Radix {
    /// 10 進。
    Decimal,
    /// 16 進。
    Hex,
    /// 8 進。
    Octal,
}

/// 整数の字句の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Integer {
    /// 64 ビットに切った値。
    pub(super) value: u64,
    /// 桁の種類。
    pub(super) radix: Radix,
    /// 後ろに `u` か `l` が付くか。値は 32 ビットに切ってある。
    pub(super) short: bool,
    /// 符号の無い数か (`u` が付くか、10 進でなくて何も付かない)。
    pub(super) unsigned: bool,
    /// 64 ビットに収まらなかったか。
    pub(super) over: bool,
}

/// 名前の先頭になれるか。
///
/// # 契約
/// - 後: 英字と下線だけ @kani(d3dcompiler_preprocess_scan)
///
/// 篩型で絞らない: どのバイトでも
#[flux_rs::spec(fn(u8) -> bool)]
const fn head(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

/// 名前の中に置けるか。
///
/// # 契約
/// - 後: 英数字と下線だけ @kani(d3dcompiler_preprocess_scan)
///
/// 篩型で絞らない: どのバイトでも
#[flux_rs::spec(fn(u8) -> bool)]
const fn inner(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// `bytes` の `from` から続く、`wanted` に合うバイトの終わり。
///
/// # 契約
/// - 後: 合わない最初の位置か、終わり
///
/// 篩型で絞らない: 位置はどの値でも (外なら `from` のまま)
#[flux_rs::spec(fn(&[u8], usize, fn(u8) -> bool) -> usize)]
fn run(bytes: &[u8], from: usize, wanted: fn(u8) -> bool) -> usize {
    let rest = bytes.get(from..).unwrap_or_default();
    from.saturating_add(rest.iter().position(|&byte| !wanted(byte)).unwrap_or(rest.len()))
}

/// 先頭の名前の長さ。`::` でつないだ名前は 1 つの字句で、終わりの扱いは Windows のとおり。
///
/// # 契約
/// - 拒む: 名前で始まらなければ `None`
/// - 後: 名前の長さ。ソースの最後の `::` は名前に含み、先頭の `::` は 1 字だけの名前がソースの最後にあるときはつながない @test(sake::guests d3dpretok::the_default_host_matches_windows) @kani(d3dcompiler_preprocess_scan)
///
/// 篩型で絞らない: 中身はどの値でも
#[flux_rs::spec(fn(&[u8]) -> Option<usize>)]
fn word(bytes: &[u8]) -> Option<usize> {
    let mut end = match bytes {
        [b':', b':', first, _, ..] if head(*first) => 2,
        [first, ..] if head(*first) => 0,
        _ => return None,
    };
    loop {
        end = run(bytes, end, inner);
        match bytes.get(end..) {
            Some([b':', b':']) => return Some(bytes.len()),
            Some([b':', b':', next, ..]) if inner(*next) => end = end.saturating_add(2),
            _ => return Some(end),
        }
    }
}

/// `at` の指数部の終わり。
///
/// # 契約
/// - 拒む: 数字のある指数部でなければ `None`
/// - 後: 指数部の終わり @kani(d3dcompiler_preprocess_scan)
///
/// 篩型で絞らない: 中身も位置もどの値でも
#[flux_rs::spec(fn(&[u8], usize) -> Option<usize>)]
fn exponent(bytes: &[u8], at: usize) -> Option<usize> {
    if !matches!(bytes.get(at), Some(b'e' | b'E')) {
        return None;
    }
    let sign = at.saturating_add(1);
    let digits = if matches!(bytes.get(sign), Some(b'+' | b'-')) { sign.saturating_add(1) } else { sign };
    let end = run(bytes, digits, |byte| byte.is_ascii_digit());
    (end > digits).then_some(end)
}

/// 先頭の小数の長さ。
///
/// # 契約
/// - 拒む: 点も指数部も無いか、数字が無ければ `None`
/// - 後: 後ろの 1 字の型も含む長さ @test(sake::guests d3dpretok::the_default_host_matches_windows) @kani(d3dcompiler_preprocess_scan)
///
/// 篩型で絞らない: 中身はどの値でも
#[flux_rs::spec(fn(&[u8]) -> Option<usize>)]
fn float(bytes: &[u8]) -> Option<usize> {
    const NAMED: [&[u8]; 4] = [b"1.#INF", b"1.#IND", b"1.#QNAN", b"1.#SNAN"];
    let whole = run(bytes, 0, |byte| byte.is_ascii_digit());
    let end = if let Some(named) = NAMED.into_iter().find(|named| bytes.starts_with(named)) {
        named.len()
    } else if bytes.get(whole) == Some(&b'.') {
        let part = whole.saturating_add(1);
        let end = run(bytes, part, |byte| byte.is_ascii_digit());
        if whole == 0 && end == part {
            return None;
        }
        exponent(bytes, end).unwrap_or(end)
    } else if whole > 0 {
        exponent(bytes, whole)?
    } else {
        return None;
    };
    Some(end.saturating_add(usize::from(matches!(bytes.get(end), Some(b'f' | b'F' | b'h' | b'H' | b'l' | b'L')))))
}

/// 先頭の整数の、桁の種類と、桁の範囲と、型まで含む長さ。
///
/// # 契約
/// - 拒む: 数字で始まらなければ `None`
/// - 後: `0x` は小文字だけで、後ろに桁が無ければ 0 だけの整数。0 で始まる 0 から 7 の並びは 8 進で、0 だけなら 10 進。型は `u` と `l` を 1 つずつまで @test(sake::guests d3dpretok::the_default_host_matches_windows) @kani(d3dcompiler_preprocess_scan)
///
/// 篩型で絞らない: 中身はどの値でも
#[flux_rs::spec(fn(&[u8]) -> Option<(Radix, (usize, usize), usize)>)]
fn integer(bytes: &[u8]) -> Option<(Radix, (usize, usize), usize)> {
    let (radix, digits) = match bytes {
        [b'0', b'x', next, ..] if next.is_ascii_hexdigit() => (Radix::Hex, (2, run(bytes, 2, |byte| byte.is_ascii_hexdigit()))),
        [b'0', ..] => {
            let end = run(bytes, 0, |byte| matches!(byte, b'0'..=b'7'));
            let zeros = run(bytes, 0, |byte| byte == b'0');
            (if zeros == end { Radix::Decimal } else { Radix::Octal }, (0, end))
        }
        [b'1'..=b'9', ..] => (Radix::Decimal, (0, run(bytes, 0, |byte| byte.is_ascii_digit()))),
        _ => return None,
    };
    let suffix = match bytes.get(digits.1..) {
        Some([b'u' | b'U', b'l' | b'L', ..] | [b'l' | b'L', b'u' | b'U', ..]) => 2,
        Some([b'u' | b'U' | b'l' | b'L', ..]) => 1,
        _ => 0,
    };
    Some((radix, digits, digits.1.saturating_add(suffix)))
}

/// 逆斜線の後ろの 1 字の値と、その長さ (逆斜線は数えない)。
///
/// # 契約
/// - 拒む: 何も無ければ `None`
/// - 後: `x` と 16 進、3 桁までの 8 進、決まった英字、それ以外はその字 @test(sake::guests d3dpreprag::the_default_host_matches_windows) @kani(d3dcompiler_preprocess_scan)
///
/// 篩型で絞らない: 中身はどの値でも
#[flux_rs::spec(fn(&[u8]) -> Option<(u8, usize)>)]
pub(super) fn escape(bytes: &[u8]) -> Option<(u8, usize)> {
    let first = *bytes.first()?;
    let value = |digits: &[u8], radix: u32| {
        digits.iter().fold(0u32, |value, &digit| value.wrapping_mul(radix).wrapping_add(char::from(digit).to_digit(radix).unwrap_or(0))).to_le_bytes()[0]
    };
    Some(match first {
        b'x' => {
            let end = run(bytes, 1, |byte| byte.is_ascii_hexdigit());
            (value(bytes.get(1..end).unwrap_or_default(), 16), end)
        }
        b'0'..=b'7' => {
            let end = run(bytes, 0, |byte| matches!(byte, b'0'..=b'7')).min(3);
            (value(bytes.get(..end).unwrap_or_default(), 8), end)
        }
        b'a' => (7, 1),
        b'b' => (8, 1),
        b't' => (9, 1),
        b'n' => (10, 1),
        b'v' => (11, 1),
        b'f' => (12, 1),
        b'r' => (13, 1),
        other => (other, 1),
    })
}

/// 整数の字句 `bytes` が `'a'` の形か。
///
/// # 契約
/// - 後: 引用符で始まれば真
///
/// 篩型で絞らない: 中身はどの値でも
#[flux_rs::spec(fn(&[u8]) -> bool)]
pub(super) fn quoted(bytes: &[u8]) -> bool {
    bytes.first() == Some(&b'\'')
}

/// 引用符の中の文字 `bytes` の、逆斜線を解いた値。
///
/// # 契約
/// - 後: 逆斜線の並びを 1 字にした中身 @test(sake::guests d3dpreprag::the_default_host_matches_windows)
///
/// 篩型で絞らない: 中身はどの値でも
#[flux_rs::spec(fn(&[u8]) -> Vec<u8>)]
pub(super) fn unescape(bytes: &[u8]) -> Vec<u8> {
    let (mut out, mut rest) = (Vec::with_capacity(bytes.len()), bytes);
    while let Some((&first, tail)) = rest.split_first() {
        let escaped = if first == b'\\' { escape(tail) } else { None };
        match escaped {
            Some((byte, size)) => {
                out.push(byte);
                rest = tail.get(size..).unwrap_or_default();
            }
            None => {
                out.push(first);
                rest = tail;
            }
        }
    }
    out
}

/// 先頭の 1 字の引用符の字句の種類と長さ。
///
/// # 契約
/// - 拒む: 閉じる引用符のある 1 字でなければ `None` (引用符だけが記号になる)
/// - 後: 逆斜線があれば [`Kind::Quote`]、無ければ [`Kind::Integer`] @test(sake::guests d3dpretok::the_default_host_matches_windows) @kani(d3dcompiler_preprocess_scan)
///
/// 篩型で絞らない: 中身はどの値でも
#[flux_rs::spec(fn(&[u8]) -> Option<(Kind, usize)>)]
fn quote(bytes: &[u8]) -> Option<(Kind, usize)> {
    match bytes {
        [b'\'', b'\\', rest @ ..] => {
            let (_, size) = escape(rest)?;
            (rest.get(size) == Some(&b'\'')).then_some((Kind::Quote, size.saturating_add(3)))
        }
        [b'\'', first, b'\'', ..] if *first != b'\'' => Some((Kind::Integer, 3)),
        _ => None,
    }
}

/// 先頭の記号の長さ。
///
/// # 契約
/// - 後: 決まった 2 字と 3 字の記号の長さか 1 @test(sake::guests d3dpretok::the_default_host_matches_windows) @kani(d3dcompiler_preprocess_scan)
///
/// 篩型で絞らない: 中身はどの値でも
#[flux_rs::spec(fn(&[u8]) -> usize)]
fn mark(bytes: &[u8]) -> usize {
    match bytes {
        [b'<', b'<', b'=', ..] | [b'>', b'>', b'=', ..] | [b'.', b'.', b'.', ..] => 3,
        [b'&', b'&', ..]
        | [b'|', b'|', ..]
        | [b'=' | b'!' | b'<' | b'>' | b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^', b'=', ..]
        | [b'<', b'<', ..]
        | [b'>', b'>', ..]
        | [b'+', b'+', ..]
        | [b'-', b'-' | b'>', ..]
        | [b':', b':', ..]
        | [b'#', b'#', ..] => 2,
        _ => 1,
    }
}

/// 文字の並び `bytes` の先頭の字句の種類と長さ。空白・注釈・行の終わり・文字列は、呼ぶ側が先に除く。
///
/// # 契約
/// - 後: 1 バイト以上で、`bytes` を超えない長さ @test(sake::guests d3dpretok::the_default_host_matches_windows) @kani(d3dcompiler_preprocess_scan)
///
/// 篩型で絞らない: 中身はどの値でも (空なら 1 バイトの記号)
#[flux_rs::spec(fn(&[u8]) -> (Kind, usize))]
pub(super) fn token(bytes: &[u8]) -> (Kind, usize) {
    if let Some(size) = word(bytes) {
        return (Kind::Word, size);
    }
    if let Some(size) = float(bytes) {
        return (Kind::Float, size);
    }
    if let Some((_, _, size)) = integer(bytes) {
        return (Kind::Integer, size);
    }
    quote(bytes).unwrap_or_else(|| (Kind::Mark, mark(bytes)))
}

/// 整数の字句 `bytes` の値。
///
/// # 契約
/// - 後: 64 ビットに切った値。`u` か `l` が付けば 32 ビットに切る。`'a'` は符号の無い短い数 @test(sake::guests d3dpretok::the_default_host_matches_windows) @kani(d3dcompiler_preprocess_values)
///
/// 篩型で絞らない: 整数の字句でなければ 0
#[flux_rs::spec(fn(&[u8]) -> Integer)]
pub(super) fn value(bytes: &[u8]) -> Integer {
    if let [b'\'', first, ..] = bytes {
        return Integer { value: u64::from(*first), radix: Radix::Decimal, short: true, unsigned: true, over: false };
    }
    let Some((radix, (start, end), _)) = integer(bytes) else {
        return Integer { value: 0, radix: Radix::Decimal, short: false, unsigned: false, over: false };
    };
    let base = match radix {
        Radix::Decimal => 10,
        Radix::Hex => 16,
        Radix::Octal => 8,
    };
    let (mut value, mut over) = (0u64, false);
    for &digit in bytes.get(start..end).unwrap_or_default() {
        let digit = u64::from(char::from(digit).to_digit(16).unwrap_or(0));
        over |= value.checked_mul(base).and_then(|value| value.checked_add(digit)).is_none();
        value = value.wrapping_mul(base).wrapping_add(digit);
    }
    let suffix = bytes.get(end..).unwrap_or_default();
    let short = !suffix.is_empty();
    let unsigned = (radix != Radix::Decimal && !short) || suffix.iter().any(|byte| matches!(byte, b'u' | b'U'));
    Integer { value: if short { value & u64::from(u32::MAX) } else { value }, radix, short, unsigned, over }
}

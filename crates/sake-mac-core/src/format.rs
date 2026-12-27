//! `printf` の書式。ゲストのメモリもレジスタも知らない計算で、引数は [`Arguments`] から順に取る。
//!
//! 規則は C の標準 (C17 7.21.6.1) と、macOS の libc の決め方 (`%p` は `0x` を付けた十六進、`%s` の NULL は
//! `(null)`)。小数は二進の値の正確な十進の展開を、偶数への丸めで切る。

use sake_num::{Absent, OrAbsent as _};

mod float;
mod mac_roman;

/// 書く長さの上限。これより長い欄は扱わない。
pub const LIMIT: usize = 1 << 20;

/// 可変長引数の読み口。
pub trait Arguments {
    /// 次の整数かポインタの引数 (64 ビット)。読めなければ `None`。
    fn integer(&mut self) -> Option<u64>;
    /// 次の `double` の引数のビット。読めなければ `None`。
    fn double(&mut self) -> Option<u64>;
    /// `at` からの、0 の手前まで。`most` バイトまで読めば止める。読めなければ `None`。
    fn string(&mut self, at: u64, most: usize) -> Option<Vec<u8>>;
    /// `%@` のオブジェクト `at` の説明 (UTF-8)。オブジェクトを持たない書式と、読めないものは `None`。
    fn object(&mut self, at: u64) -> Option<Vec<u8>>;
}

/// 書式にできない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unformatted {
    /// 扱わない指定 (`%n`・`%ls`・`%Lf`・`%a`・番号付きの引数など)。
    Directive,
    /// 引数が読めない。
    Argument,
    /// [`LIMIT`] より長い。
    Long,
}

/// 書式にした結果。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Formatted {
    /// 書くバイト列。
    pub bytes: Vec<u8>,
    /// `bytes` の中の、`%s` の文字列そのもの (詰め物を除く) の始まりと終わり。順に並ぶ。
    strings: Vec<(usize, usize)>,
}

/// 文字列でない所を stdio に渡す一つ分の長さ (macOS の詰め物の一つ分)。
const PIECE: usize = 16;

impl Formatted {
    /// stdio に順に渡す分け方: `%s` の文字列は一つのまま、他は短く分ける。
    ///
    /// # 契約
    /// - 後: 続けると [`Formatted::bytes`] @test(a_string_is_handed_over_whole)
    #[must_use]
    pub fn pieces(&self) -> Vec<&[u8]> {
        let mut pieces = Vec::new();
        let mut at = 0;
        for &(start, end) in &self.strings {
            pieces.extend(self.bytes.get(at..start).absent_default(Absent::PastEnd).chunks(PIECE));
            pieces.extend(self.bytes.get(start..end).filter(|text| !text.is_empty()));
            at = end;
        }
        pieces.extend(self.bytes.get(at..).absent_default(Absent::PastEnd).chunks(PIECE));
        pieces
    }
}

/// 指定の旗。
#[derive(Clone, Copy, Debug, Default)]
struct Flags {
    left: bool,
    plus: bool,
    space: bool,
    alternate: bool,
    zero: bool,
}

/// 長さの指定の、読む幅 (ビット)。
#[derive(Clone, Copy, Debug)]
enum Length {
    Char,
    Short,
    Int,
    Long,
}

impl Length {
    const fn bits(self) -> u32 {
        match self {
            Length::Char => 8,
            Length::Short => 16,
            Length::Int => 32,
            Length::Long => 64,
        }
    }

    /// 下の `bits` ビット。
    const fn unsigned(self, value: u64) -> u64 {
        let shift = 64_u32.saturating_sub(self.bits());
        value.wrapping_shl(shift).wrapping_shr(shift)
    }

    /// 下の `bits` ビットを符号の有る数として読んだ値。
    const fn signed(self, value: u64) -> i64 {
        let shift = 64_u32.saturating_sub(self.bits());
        value.wrapping_shl(shift).cast_signed().wrapping_shr(shift)
    }
}

/// 一つの指定。
struct Spec {
    flags: Flags,
    width: usize,
    precision: Option<usize>,
    length: Length,
    /// `%` と変換の文字の間に何も無い。
    bare: bool,
    /// 幅か精度を引数から取る (`*`)。
    starred: bool,
}

/// 書式の文字の読み口。
struct Reader<'a> {
    format: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.format.get(self.at).copied()
    }

    fn take(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.at = self.at.saturating_add(1);
        Some(byte)
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        if found {
            self.at = self.at.saturating_add(1);
        }
        found
    }

    fn number(&mut self) -> Result<usize, Unformatted> {
        let mut value = 0_usize;
        while let Some(digit @ b'0'..=b'9') = self.peek() {
            self.at = self.at.saturating_add(1);
            value = value.saturating_mul(10).saturating_add(usize::from(digit.saturating_sub(b'0')));
            if value > LIMIT {
                return Err(Unformatted::Long);
            }
        }
        Ok(value)
    }
}

/// `*` の引数 (int)。
fn star<A: Arguments>(arguments: &mut A) -> Result<i64, Unformatted> {
    Ok(Length::Int.signed(arguments.integer().ok_or(Unformatted::Argument)?))
}

fn size(value: u64) -> Result<usize, Unformatted> {
    usize::try_from(value).ok().filter(|value| *value <= LIMIT).ok_or(Unformatted::Long)
}

/// `%` の後ろの、変換の文字の前まで。
fn spec<A: Arguments>(reader: &mut Reader<'_>, arguments: &mut A) -> Result<Spec, Unformatted> {
    let mut flags = Flags::default();
    let start = reader.at;
    loop {
        match reader.peek() {
            Some(b'-') => flags.left = true,
            Some(b'+') => flags.plus = true,
            Some(b' ') => flags.space = true,
            Some(b'#') => flags.alternate = true,
            Some(b'0') => flags.zero = true,
            _ => break,
        }
        reader.at = reader.at.saturating_add(1);
    }
    let width = if reader.eat(b'*') {
        // (負の幅は左寄せ)
        let given = star(arguments)?;
        flags.left |= given < 0;
        size(given.unsigned_abs())?
    } else {
        reader.number()?
    };
    let precision = if reader.eat(b'.') {
        if reader.eat(b'*') {
            // (負の精度は無いのと同じ)
            let given = star(arguments)?;
            u64::try_from(given).ok().map(size).transpose()?
        } else {
            Some(reader.number()?)
        }
    } else {
        None
    };
    let length = if reader.eat(b'h') {
        if reader.eat(b'h') { Length::Char } else { Length::Short }
    } else if reader.eat(b'l') {
        // (`l` も `ll` も 64 ビット)
        reader.eat(b'l');
        Length::Long
    } else if reader.eat(b'z') || reader.eat(b'j') || reader.eat(b't') || reader.eat(b'q') {
        Length::Long
    } else {
        Length::Int
    };
    let bare = reader.at == start;
    let starred = reader.format.get(start..reader.at).is_some_and(|written| written.contains(&b'*'));
    Ok(Spec { flags, width, precision, length, bare, starred })
}

/// 欄一つ: 符号などの前置きと本体を、幅まで詰めて足す。`zeros` なら前置きと本体の間を 0 で詰める。
fn field(out: &mut Vec<u8>, spec: &Spec, prefix: &[u8], body: &[u8], zeros: bool) -> Result<(), Unformatted> {
    let used = prefix.len().saturating_add(body.len());
    let fill = spec.width.saturating_sub(used);
    if out.len().saturating_add(used).saturating_add(fill) > LIMIT {
        return Err(Unformatted::Long);
    }
    let pad = |out: &mut Vec<u8>, byte: u8| out.resize(out.len().saturating_add(fill), byte);
    if spec.flags.left {
        out.extend_from_slice(prefix);
        out.extend_from_slice(body);
        pad(out, b' ');
    } else if zeros {
        out.extend_from_slice(prefix);
        pad(out, b'0');
        out.extend_from_slice(body);
    } else {
        pad(out, b' ');
        out.extend_from_slice(prefix);
        out.extend_from_slice(body);
    }
    Ok(())
}

/// 符号の前置き。
const fn sign(flags: Flags, negative: bool) -> &'static [u8] {
    if negative {
        b"-"
    } else if flags.plus {
        b"+"
    } else if flags.space {
        b" "
    } else {
        b""
    }
}

/// 整数の欄。`radix` は 8・10・16。
fn integer(out: &mut Vec<u8>, spec: &Spec, prefix: &[u8], value: u64, radix: u64, upper: bool) -> Result<(), Unformatted> {
    let digits: &[u8; 16] = if upper { b"0123456789ABCDEF" } else { b"0123456789abcdef" };
    let mut body = Vec::new();
    let mut rest = value;
    while rest != 0 {
        let digit = rest.checked_rem(radix).and_then(|digit| usize::try_from(digit).ok()).and_then(|digit| digits.get(digit));
        body.push(*digit.ok_or(Unformatted::Directive)?);
        rest = rest.checked_div(radix).ok_or(Unformatted::Directive)?;
    }
    // 精度は桁の数の下限で、無ければ 1 (0 は精度 0 なら一桁も書かない)
    let least = spec.precision.absent(Absent::Omitted, 1);
    body.resize(body.len().max(least), b'0');
    // (八進の `#` は、先頭が 0 になるまで桁を足す)
    if radix == 8 && spec.flags.alternate && body.last() != Some(&b'0') {
        body.push(b'0');
    }
    body.reverse();
    field(out, spec, prefix, &body, spec.flags.zero && spec.precision.is_none())
}

/// 一つの変換を足す。
fn convert<A: Arguments>(out: &mut Vec<u8>, strings: &mut Vec<(usize, usize)>, spec: &Spec, conversion: u8, arguments: &mut A) -> Result<(), Unformatted> {
    let next = |arguments: &mut A| arguments.integer().ok_or(Unformatted::Argument);
    match conversion {
        b'd' | b'i' => {
            let value = spec.length.signed(next(arguments)?);
            integer(out, spec, sign(spec.flags, value < 0), value.unsigned_abs(), 10, false)
        }
        b'u' => integer(out, spec, b"", spec.length.unsigned(next(arguments)?), 10, false),
        b'o' => integer(out, spec, b"", spec.length.unsigned(next(arguments)?), 8, false),
        b'x' | b'X' => {
            let value = spec.length.unsigned(next(arguments)?);
            let upper = conversion == b'X';
            let prefix: &[u8] = match (spec.flags.alternate && value != 0, upper) {
                (false, _) => b"",
                (true, false) => b"0x",
                (true, true) => b"0X",
            };
            integer(out, spec, prefix, value, 16, upper)
        }
        b'p' => integer(out, spec, b"0x", next(arguments)?, 16, false),
        b'c' if !matches!(spec.length, Length::Long) => {
            let [byte, ..] = next(arguments)?.to_le_bytes();
            field(out, spec, b"", &[byte], false)
        }
        b's' if !matches!(spec.length, Length::Long) => {
            let at = next(arguments)?;
            let most = spec.precision.absent(Absent::Omitted, LIMIT);
            let mut text = if at == 0 { b"(null)".to_vec() } else { arguments.string(at, most).ok_or(Unformatted::Argument)? };
            text.truncate(most);
            // (詰め物が左か右かで、文字列の始まりが決まる)
            let before = if spec.flags.left { 0 } else { spec.width.saturating_sub(text.len()) };
            let start = out.len().saturating_add(before);
            field(out, spec, b"", &text, false)?;
            strings.push((start, start.saturating_add(text.len())));
            Ok(())
        }
        b'f' | b'F' | b'e' | b'E' | b'g' | b'G' => {
            let value = f64::from_bits(arguments.double().ok_or(Unformatted::Argument)?);
            let upper = conversion.is_ascii_uppercase();
            let negative = value.is_sign_negative() && !value.is_nan();
            let prefix = sign(spec.flags, negative);
            if value.is_finite() {
                let precision = spec.precision.absent(Absent::Omitted, 6);
                let body = float::finite(value.abs(), conversion.to_ascii_lowercase(), precision, spec.flags.alternate, upper).ok_or(Unformatted::Long)?;
                field(out, spec, prefix, &body, spec.flags.zero)
            } else {
                let body: &[u8] = match (value.is_nan(), upper) {
                    (true, false) => b"nan",
                    (true, true) => b"NAN",
                    (false, false) => b"inf",
                    (false, true) => b"INF",
                };
                field(out, spec, prefix, body, false)
            }
        }
        _ => Err(Unformatted::Directive),
    }
}

/// `format` (終わりの 0 を含まない) を `arguments` で書いた結果。
///
/// # 契約
/// - 拒む: 扱わない指定、読めない引数、[`LIMIT`] より長い結果 @test(what_cannot_be_formatted_is_refused)
/// - 後: C の `printf` が書くバイト列 @test(integers_match_a_slow_formatting)
///
/// # Errors
/// 上の拒む条件なら [`Unformatted`]。
pub fn format<A: Arguments>(format: &[u8], arguments: &mut A) -> Result<Formatted, Unformatted> {
    run(format, arguments, Dialect::C)
}

/// `+[NSString stringWithFormat:]` の結果 (UTF-8)。`format` も UTF-8。
///
/// C の指定と違う所は macOS 26 の記録 (`guest/mac/golden/format.stdout`): `%@` はオブジェクトの説明で、幅と精度を
/// 無視する。`%s` のバイトは Mac Roman で読む。指定の無い `%c` はバイトをそのまま文字の番号にし、指定があれば
/// Mac Roman で読む。0 の `%c` は何も足さない。
///
/// # 契約
/// - 拒む: C の書式で拒むもの、`*` や長さを付けた `%@`、指定を付けた 0 の `%c` @test(what_foundation_was_not_seen_to_do_is_refused)
/// - 後: macOS と同じ文字 @test(foundation_reads_bytes_as_mac_roman)
///
/// # Errors
/// 上の拒む条件なら [`Unformatted`]。
pub fn foundation<A: Arguments>(format: &[u8], arguments: &mut A) -> Result<Vec<u8>, Unformatted> {
    run(format, arguments, Dialect::Foundation).map(|formatted| formatted.bytes)
}

/// 書式の読み方。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialect {
    C,
    Foundation,
}

/// `%@` を足す。
fn object<A: Arguments>(out: &mut Vec<u8>, spec: &Spec, arguments: &mut A) -> Result<(), Unformatted> {
    if spec.starred || !matches!(spec.length, Length::Int) {
        return Err(Unformatted::Directive);
    }
    let at = arguments.integer().ok_or(Unformatted::Argument)?;
    let text = if at == 0 { b"(null)".to_vec() } else { arguments.object(at).ok_or(Unformatted::Argument)? };
    out.extend_from_slice(&text);
    Ok(())
}

/// 変換の足した `out` の `from` からを、Foundation の読む文字の UTF-8 にする。
fn decode(out: &mut Vec<u8>, from: usize, spec: &Spec, conversion: u8) -> Result<(), Unformatted> {
    let bytes = out.split_off(from);
    if conversion == b'c' && !spec.bare && bytes.contains(&0) {
        return Err(Unformatted::Directive);
    }
    let mut text = String::new();
    for byte in bytes {
        if conversion != b'c' || !spec.bare {
            text.push(mac_roman::decode(byte));
        } else if byte != 0 {
            text.push(char::from(byte));
        }
    }
    out.extend_from_slice(text.as_bytes());
    Ok(())
}

fn run<A: Arguments>(format: &[u8], arguments: &mut A, dialect: Dialect) -> Result<Formatted, Unformatted> {
    let mut out = Vec::new();
    let mut strings = Vec::new();
    let mut reader = Reader { format, at: 0 };
    while let Some(byte) = reader.take() {
        if byte != b'%' {
            out.push(byte);
        } else if reader.eat(b'%') {
            out.push(b'%');
        } else {
            let spec = spec(&mut reader, arguments)?;
            let conversion = reader.take().ok_or(Unformatted::Directive)?;
            match dialect {
                Dialect::C => convert(&mut out, &mut strings, &spec, conversion, arguments)?,
                Dialect::Foundation if conversion == b'@' => object(&mut out, &spec, arguments)?,
                Dialect::Foundation => {
                    let from = out.len();
                    convert(&mut out, &mut strings, &spec, conversion, arguments)?;
                    decode(&mut out, from, &spec, conversion)?;
                }
            }
        }
        if out.len() > LIMIT {
            return Err(Unformatted::Long);
        }
    }
    Ok(Formatted { bytes: out, strings })
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;

//! 問い合わせの名前に書いた数 (`{ushort=1}` など) の読み方。全て Windows 実機 (guest/wicnumbers.golden) で測った。
//!
//! - 十進の数は、前後の空白・符号・括弧・桁の区切り・小数・指数を読み、整数の型へは半分を偶数へ丸める。
//! - `&H` と `&O` と `&` で始まる数は 16 進か 8 進のビットの並び。

use super::query::Miss;

/// 数の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Numeric {
    /// char。
    Char,
    /// uchar。
    Uchar,
    /// short。
    Short,
    /// ushort。
    Ushort,
    /// int と long。
    Int,
    /// uint と ulong。
    Uint,
    /// float。
    Float,
    /// double。
    Double,
}

impl Numeric {
    /// 型の名前から。`is` は、読んだ名前が与えた名前と同じか。
    ///
    /// # 契約
    /// - 拒む: 数の型でない名前は `None` @test(names_are_read_as_windows)
    /// - 後: 名前の型 @test(names_are_read_as_windows)
    ///
    /// 篩型で絞らない: 名前はどの文字列でも (拒む)
    #[flux_rs::spec(fn(F) -> Option<Self>)]
    pub(super) fn named<F: Fn(&str) -> bool>(is: F) -> Option<Numeric> {
        const NAMES: [(&str, Numeric); 10] = [
            ("char", Numeric::Char),
            ("uchar", Numeric::Uchar),
            ("short", Numeric::Short),
            ("ushort", Numeric::Ushort),
            ("int", Numeric::Int),
            ("long", Numeric::Int),
            ("uint", Numeric::Uint),
            ("ulong", Numeric::Uint),
            ("float", Numeric::Float),
            ("double", Numeric::Double),
        ];
        for (name, kind) in NAMES {
            if is(name) {
                return Some(kind);
            }
        }
        None
    }
}

/// 数の書き方のどちらか。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Written {
    /// 十進。
    Decimal(Decimal),
    /// 16 進か 8 進のビットの並びと、頭の 0 を除いた桁の数。
    Bits(u128, usize),
}

/// 十進の数。値は `digits` の並ぶ整数に 10 の `power` 乗を掛けたもの。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Decimal {
    /// 負の符号が付いていたか。
    negative: bool,
    /// 頭の 0 を除いた桁 (0 から 9)。0 なら空。
    digits: Vec<u8>,
    /// 10 の冪。
    power: i32,
}

/// 指数の、測った一番大きい桁の上限。
const MOST: i32 = 1_000_000_000;
/// 倍精度の数へ読む桁の数。次の桁が 5 以上なら切り上げる。
const EXACT: usize = 19;
/// 単精度の数の、丸め方を測った桁の数。
const SHORT: usize = 9;
/// 単精度に丸めると無限大になる一番小さい数 (2^128 - 2^103)。
const SINGLE: f64 = 340_282_356_779_733_661_637_539_395_458_142_568_448.0;

/// 問い合わせの数を、番号の名前にする。
///
/// # 契約
/// - 拒む: 読めない書き方は `Mismatch`、型に収まらなければ `Range`、測っていない長さの指数とビットの並びは `Unmeasured` @test(names_are_read_as_windows)
/// - 後: 番号と、十進として読んだか (読めなくても)。番号に収まらない数は `None` @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 文字列はどの値でも (拒む)
#[flux_rs::spec(fn(Numeric, &[u16]) -> (Result<Option<u16>, Miss>, bool))]
pub(super) fn key(kind: Numeric, text: &[u16]) -> (Result<Option<u16>, Miss>, bool) {
    let text = trimmed(text);
    match text.split_first() {
        Some((&0x26, rest)) => (bits(rest).and_then(|written| coerced(kind, &written)), false),
        _ => (decimal(text).and_then(|value| coerced(kind, &Written::Decimal(value))), true),
    }
}

/// 空白か。
///
/// # 契約
/// - 後: Unicode の空白なら真 @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 文字はどの値でも
#[flux_rs::spec(fn(u16) -> bool)]
const fn is_space(unit: u16) -> bool {
    matches!(unit, 0x09..=0x0d | 0x20 | 0x85 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000)
}

/// `radix` 進の桁の値。
///
/// # 契約
/// - 拒む: ASCII の桁でなければ `None` @test(names_are_read_as_windows)
/// - 後: 桁の値 @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 文字はどの値でも (拒む)
#[flux_rs::spec(fn(u16, u32) -> Option<u8>)]
pub(super) fn digit(unit: u16, radix: u32) -> Option<u8> {
    let byte = u8::try_from(unit).ok()?;
    u8::try_from(char::from(byte).to_digit(radix)?).ok()
}

/// 前後の空白を除く。
///
/// # 契約
/// - 後: 空白で始まらず終わらない部分 @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 文字列はどの値でも
#[flux_rs::spec(fn(&[u16]) -> &[u16])]
const fn trimmed(text: &[u16]) -> &[u16] {
    let mut text = text;
    while let Some((&first, rest)) = text.split_first() {
        if !is_space(first) {
            break;
        }
        text = rest;
    }
    while let Some((&last, rest)) = text.split_last() {
        if !is_space(last) {
            break;
        }
        text = rest;
    }
    text
}

/// `&` の後のビットの並び。
///
/// # 契約
/// - 拒む: 桁が無いか、桁でない文字があれば `Mismatch` @test(names_are_read_as_windows)
/// - 後: 頭の 0 を除いた桁の並びの値と、その桁の数 @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 文字列はどの値でも (拒む)
#[flux_rs::spec(fn(&[u16]) -> Result<Written, Miss>)]
fn bits(text: &[u16]) -> Result<Written, Miss> {
    let (radix, digits) = match text.split_first() {
        Some((&(0x48 | 0x68), rest)) => (16, rest),
        Some((&(0x4f | 0x6f), rest)) => (8, rest),
        _ => (8, text),
    };
    if digits.is_empty() {
        return Err(Miss::Mismatch);
    }
    let mut value = 0_u128;
    let mut count = 0_usize;
    for &unit in digits {
        let digit = digit(unit, radix).ok_or(Miss::Mismatch)?;
        value = value.saturating_mul(u128::from(radix)).saturating_add(u128::from(digit));
        if value != 0 {
            count = count.saturating_add(1);
        }
    }
    Ok(Written::Bits(value, count))
}

/// 桁の並びの読み方の途中。
#[derive(Clone, Debug, Default)]
struct Digits {
    /// 桁。
    digits: Vec<u8>,
    /// 点を読んだか。
    point: bool,
    /// 点の後の桁の数。
    after: i32,
    /// 一つでも桁を読んだか。
    any: bool,
}

/// 十進の数。
///
/// # 契約
/// - 拒む: 書き方の誤りは `Mismatch`、測っていない大きさの指数と通貨の記号は `Unmeasured` @test(names_are_read_as_windows)
/// - 後: 書かれた値 @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 文字列はどの値でも (拒む)
#[flux_rs::spec(fn(&[u16]) -> Result<Decimal, Miss>)]
fn decimal(text: &[u16]) -> Result<Decimal, Miss> {
    // ドルと円の記号。どれが通貨の記号かは、地域の設定で変わる。
    if text.iter().any(|unit| matches!(unit, 0x24 | 0xa5 | 0xffe5)) {
        return Err(Miss::Unmeasured);
    }
    let (mark, rest) = match text.split_first() {
        Some((&mark @ (0x28 | 0x2b | 0x2d), rest)) => (Some(mark), trimmed(rest)),
        _ => (None, text),
    };
    let mut read = Digits::default();
    let mut rest = rest;
    while let Some((&unit, next)) = rest.split_first() {
        match unit {
            0x30..=0x39 => {
                read.any = true;
                if unit != 0x30 || !read.digits.is_empty() {
                    let [digit, _] = unit.wrapping_sub(0x30).to_le_bytes();
                    read.digits.push(digit);
                }
                if read.point {
                    read.after = read.after.saturating_add(1);
                }
            }
            0x2e if !read.point => read.point = true,
            0x2c if read.any => {}
            _ => break,
        }
        rest = next;
    }
    if !read.any {
        return Err(Miss::Mismatch);
    }
    let (exponent, rest) = exponent(rest)?;
    let negative = tail(mark, trimmed(rest))?;
    Ok(Decimal { negative, digits: read.digits, power: exponent.saturating_sub(read.after) })
}

/// 指数と、その後。
///
/// # 契約
/// - 拒む: 桁が無いか、32 ビットに収まらなければ `Mismatch`。[`MOST`] を超えれば `Unmeasured` @test(names_are_read_as_windows)
/// - 後: 指数。`e` も `d` も無ければ 0 @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 文字列はどの値でも (拒む)
#[flux_rs::spec(fn(&[u16]) -> Result<(i32, &[u16]), Miss>)]
fn exponent(text: &[u16]) -> Result<(i32, &[u16]), Miss> {
    let Some((&(0x44 | 0x45 | 0x64 | 0x65), rest)) = text.split_first() else { return Ok((0, text)) };
    let (negative, mut rest) = match rest.split_first() {
        Some((&0x2d, rest)) => (true, rest),
        Some((&0x2b, rest)) => (false, rest),
        _ => (false, rest),
    };
    let mut value = None;
    while let Some((&unit @ 0x30..=0x39, next)) = rest.split_first() {
        value = Some(value.unwrap_or(0_i32).saturating_mul(10).saturating_add(i32::from(unit.wrapping_sub(0x30))));
        rest = next;
    }
    match value {
        None | Some(i32::MAX) => Err(Miss::Mismatch),
        Some(value) if value > MOST => Err(Miss::Unmeasured),
        Some(value) => Ok((if negative { value.saturating_neg() } else { value }, rest)),
    }
}

/// 数の後の、括弧の終わりか後ろに付けた符号。
///
/// # 契約
/// - 拒む: ほかの文字が残れば `Mismatch` @test(names_are_read_as_windows)
/// - 後: 負の数か @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 文字列はどの値でも (拒む)
#[flux_rs::spec(fn(Option<u16>, &[u16]) -> Result<bool, Miss>)]
const fn tail(mark: Option<u16>, rest: &[u16]) -> Result<bool, Miss> {
    match (mark, rest) {
        (Some(0x28), [0x29]) | (Some(0x2d), []) | (None, [0x2d]) => Ok(true),
        (Some(0x2b) | None, []) | (None, [0x2b]) => Ok(false),
        _ => Err(Miss::Mismatch),
    }
}

/// 数を型 `kind` にしてから、番号の名前にする。
///
/// # 契約
/// - 拒む: 型に収まらなければ `Range`、[`SHORT`] 桁を超える単精度の数は `Unmeasured` @test(names_are_read_as_windows)
/// - 後: 番号。short の負の数はビットをそのまま、ほかの番号に収まらない数は `None` @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 数はどの値でも (拒む)
#[flux_rs::spec(fn(Numeric, &Written) -> Result<Option<u16>, Miss>)]
fn coerced(kind: Numeric, written: &Written) -> Result<Option<u16>, Miss> {
    let (low, high) = match kind {
        Numeric::Char => (-0x80, 0x7f),
        Numeric::Uchar => (0, 0xff),
        Numeric::Short => (-0x8000, 0x7fff),
        Numeric::Ushort => (0, 0xffff),
        Numeric::Int => (-0x8000_0000, 0x7fff_ffff),
        Numeric::Uint => (0, 0xffff_ffff),
        Numeric::Float => match written {
            Written::Decimal(value) if value.digits.len() > SHORT => return Err(Miss::Unmeasured),
            Written::Decimal(_) | Written::Bits(..) => return floated(written).and_then(singled).map(numbered),
        },
        Numeric::Double => return floated(written).map(numbered),
    };
    let value = match written {
        Written::Decimal(value) => value.rounded(if kind == Numeric::Ushort || kind == Numeric::Int { 10 } else { 20 }).map(|value| {
            // 32 ビットの符号の無い数は、丸めて一つ超えても一番大きい数になる。
            if kind == Numeric::Uint && value.up && value.whole == 0x1_0000_0000 { 0xffff_ffff } else { value.whole }
        }),
        Written::Bits(value, count) => return bits_as(kind, *value, *count, (low, high)),
    };
    match value {
        Some(value) if value >= low && value <= high => Ok(sixteen(kind, value)),
        _ => Err(Miss::Range),
    }
}

/// 収まった整数を番号にする。
///
/// # 契約
/// - 拒む: short でない負の数と、16 ビットに収まらない数は `None` @test(names_are_read_as_windows)
/// - 後: short の負の数はビットをそのまま、ほかは同じ数 @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 数はどの値でも
#[flux_rs::spec(fn(Numeric, i64) -> Option<u16>)]
fn sixteen(kind: Numeric, value: i64) -> Option<u16> {
    if kind == Numeric::Short { i16::try_from(value).ok().map(i16::cast_unsigned) } else { u16::try_from(value).ok() }
}

/// ビットの並びを整数の型にする。
///
/// # 契約
/// - 拒む: 桁が 11 を超えれば `Mismatch`、型に収まらなければ `Range` @test(names_are_read_as_windows)
/// - 後: 番号。符号の有る 16 ビットまでの型へは、32 ビットか 16 ビットの負の数としても読む @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 数はどの値でも (拒む)
#[flux_rs::spec(fn(Numeric, u128, usize, (i64, i64)) -> Result<Option<u16>, Miss>)]
fn bits_as(kind: Numeric, value: u128, count: usize, (low, high): (i64, i64)) -> Result<Option<u16>, Miss> {
    if count > 11 {
        return Err(Miss::Mismatch);
    }
    let value = u32::try_from(value).map_err(|_| Miss::Range)?;
    let short = u16::try_from(value).ok().map(|value| i64::from(value.cast_signed()));
    let fits = |value: &i64| *value >= low && *value <= high;
    let found = match kind {
        Numeric::Int => Some(i64::from(value.cast_signed())),
        Numeric::Char | Numeric::Short => Some(i64::from(value.cast_signed())).filter(fits).or(short.filter(fits)),
        Numeric::Uchar | Numeric::Ushort | Numeric::Uint | Numeric::Float | Numeric::Double => Some(i64::from(value)).filter(fits),
    };
    found.map(|value| sixteen(kind, value)).ok_or(Miss::Range)
}

/// 整数への丸めの結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rounded {
    /// 整数。
    whole: i64,
    /// 0 から遠い方へ丸めたか。
    up: bool,
}

impl Decimal {
    /// 整数に丸める。半分は偶数へ。
    ///
    /// # 契約
    /// - 拒む: 点の前の桁が `most` を超えれば `None` (0 でも) @test(names_are_read_as_windows)
    /// - 後: 一番近い整数。32 ビットを超える数は、超えたままの大きい数 @test(names_are_read_as_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (拒む)
    #[flux_rs::spec(fn(&Self, i32) -> Option<Rounded>)]
    fn rounded(&self, most: i32) -> Option<Rounded> {
        let count = i32::try_from(self.digits.len().max(1)).ok()?;
        let before = count.saturating_add(self.power);
        if before > most {
            return None;
        }
        // 点の前の桁と、点の後の初めの桁と、その後に 0 でない桁があるか。
        let mut whole = 0_i64;
        let mut half = 0_u8;
        let mut more = false;
        let mut at = before;
        for &digit in &self.digits {
            match at {
                1.. => whole = whole.saturating_mul(10).saturating_add(i64::from(digit)),
                0 => half = digit,
                ..0 => more |= digit != 0,
            }
            at = at.saturating_sub(1);
        }
        while at > 0 {
            whole = whole.saturating_mul(10);
            at = at.saturating_sub(1);
        }
        let up = half > 5 || (half == 5 && (more || whole % 2 == 1));
        let whole = if up { whole.saturating_add(1) } else { whole };
        Some(Rounded { whole: if self.negative { whole.saturating_neg() } else { whole }, up })
    }

    /// 倍精度の数。
    ///
    /// # 契約
    /// - 拒む: 大きすぎれば `None` @test(names_are_read_as_windows)
    /// - 後: [`EXACT`] 桁に丸めた数に一番近い数 @test(names_are_read_as_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (拒む)
    #[flux_rs::spec(fn(&Self) -> Option<f64>)]
    fn double(&self) -> Option<f64> {
        let mut text = String::new();
        text.push(if self.negative { '-' } else { '+' });
        let mut whole = 0_u128;
        for &digit in self.digits.iter().take(EXACT) {
            whole = whole.saturating_mul(10).saturating_add(u128::from(digit));
        }
        if self.digits.get(EXACT).is_some_and(|&digit| digit >= 5) {
            whole = whole.saturating_add(1);
        }
        text.push_str(&whole.to_string());
        let mut power = self.power;
        for _ in self.digits.iter().skip(EXACT) {
            power = power.saturating_add(1);
        }
        text.push('e');
        text.push_str(&power.to_string());
        text.parse::<f64>().ok().filter(|value| value.is_finite())
    }
}

/// 倍精度の数にする。
///
/// # 契約
/// - 拒む: 大きすぎる数は `Range`、30 桁からのビットの並びは `Mismatch`、測っていない長さ (21 から 29 桁) は `Unmeasured` @test(names_are_read_as_windows)
/// - 後: 一番近い数。番号に収まらないビットの並びは、どれも番号に収まらない大きい数 @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 数はどの値でも (拒む)
#[flux_rs::spec(fn(&Written) -> Result<f64, Miss>)]
fn floated(written: &Written) -> Result<f64, Miss> {
    match written {
        Written::Decimal(value) => value.double().ok_or(Miss::Range),
        Written::Bits(_, 30..) => Err(Miss::Mismatch),
        Written::Bits(_, 21..) => Err(Miss::Unmeasured),
        Written::Bits(value, _) if u64::try_from(*value).is_err() => Err(Miss::Range),
        Written::Bits(value, _) => {
            let [a, b, c, d, ..] = value.min(&0xffff_ffff).to_le_bytes();
            Ok(f64::from(u32::from_le_bytes([a, b, c, d])))
        }
    }
}

/// 単精度に丸めた数。
///
/// # 契約
/// - 拒む: 単精度に収まらなければ `Range` @test(names_are_read_as_windows)
/// - 後: 一番近い単精度の数。1e-9 より小さい数と 65536 からの数は、番号に丸めた答えが変わらないのでそのまま @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 数はどの値でも (拒む)
#[flux_rs::spec(fn(f64) -> Result<f64, Miss>)]
fn singled(value: f64) -> Result<f64, Miss> {
    let size = value.abs();
    if size >= SINGLE {
        return Err(Miss::Range);
    }
    // 番号になるのは 65536 より小さい数だけなので、丸めはその範囲だけに効く。小さすぎる数は番号 0 になる。
    Ok(if (1e-9..65536.0).contains(&size) { f64::from(crate::linear::narrow(size)).copysign(value) } else { value })
}

/// 小数を番号に丸める。半分は偶数へ。
///
/// # 契約
/// - 拒む: 16 ビットに収まらなければ `None` @test(names_are_read_as_windows)
/// - 後: 番号 @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 数はどの値でも
#[flux_rs::spec(fn(f64) -> Option<u16>)]
fn numbered(value: f64) -> Option<u16> {
    let near = value.round_ties_even();
    (0..=u16::MAX).find(|&number| f64::from(number) == near)
}

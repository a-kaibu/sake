//! 問い合わせの名前に書いた数 (`{ushort=1}` など) の読み方。全て Windows 実機 (guest/wicnumbers.golden) で測った。
//!
//! - 十進の数は、前後の空白・符号・括弧・桁の区切り・小数・指数を読み、整数の型へは半分を偶数へ丸める。
//! - `&H` と `&O` と `&` で始まる数は 16 進か 8 進のビットの並び。

use sake_num::{Absent, OrAbsent as _};

use super::query::Miss;

mod decimal;

use decimal::{Decimal, decimal, floated, numbered, singled};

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
    /// long long。
    Longlong,
    /// unsigned long long。
    Ulonglong,
}

impl Numeric {
    /// 型の名前から。`is` は、読んだ名前が与えた名前と同じか。
    ///
    /// # 契約
    /// - 拒む: 数の型でない名前は `None` @test(names_are_read_as_windows)
    /// - 後: 名前の型 @test(names_are_read_as_windows)
    pub(super) fn named<F: Fn(&str) -> bool>(is: F) -> Option<Numeric> {
        const NAMES: [(&str, Numeric); 12] = [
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
            ("longlong", Numeric::Longlong),
            ("ulonglong", Numeric::Ulonglong),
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
const fn is_space(unit: u16) -> bool {
    matches!(unit, 0x09..=0x0d | 0x20 | 0x85 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000)
}

/// `radix` 進の桁の値。
///
/// # 契約
/// - 拒む: ASCII の桁でなければ `None` @test(names_are_read_as_windows)
/// - 後: 桁の値 @test(names_are_read_as_windows)
pub(super) fn digit(unit: u16, radix: u32) -> Option<u8> {
    let byte = u8::try_from(unit).ok()?;
    u8::try_from(char::from(byte).to_digit(radix)?).ok()
}

/// 前後の空白を除く。
///
/// # 契約
/// - 後: 空白で始まらず終わらない部分 @test(names_are_read_as_windows)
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

/// 数を型 `kind` にしてから、番号の名前にする。
///
/// # 契約
/// - 拒む: 型に収まらなければ `Range`、[`SHORT`] 桁を超える単精度の数は `Unmeasured` @test(names_are_read_as_windows)
/// - 後: 番号。short の負の数はビットをそのまま、ほかの番号に収まらない数は `None` @test(names_are_read_as_windows)
fn coerced(kind: Numeric, written: &Written) -> Result<Option<u16>, Miss> {
    let (low, high) = match kind {
        Numeric::Char => (-0x80, 0x7f),
        Numeric::Uchar => (0, 0xff),
        Numeric::Short => (-0x8000, 0x7fff),
        Numeric::Ushort => (0, 0xffff),
        Numeric::Int => (-0x8000_0000, 0x7fff_ffff),
        Numeric::Uint => (0, 0xffff_ffff),
        Numeric::Longlong => (i128::from(i64::MIN), i128::from(i64::MAX)),
        Numeric::Ulonglong => (0, i128::from(u64::MAX)),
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
        // 64 ビットの型へのビットの並びは測っていない。
        Written::Bits(..) if matches!(kind, Numeric::Longlong | Numeric::Ulonglong) => return Err(Miss::Unmeasured),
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
fn sixteen(kind: Numeric, value: i128) -> Option<u16> {
    if kind == Numeric::Short { i16::try_from(value).ok().map(i16::cast_unsigned) } else { u16::try_from(value).ok() }
}

/// ビットの並びを整数の型にする。
///
/// # 契約
/// - 拒む: 桁が 11 を超えれば `Mismatch`、型に収まらなければ `Range` @test(names_are_read_as_windows)
/// - 後: 番号。符号の有る 16 ビットまでの型へは、32 ビットか 16 ビットの負の数としても読む @test(names_are_read_as_windows)
fn bits_as(kind: Numeric, value: u128, count: usize, (low, high): (i128, i128)) -> Result<Option<u16>, Miss> {
    if count > 11 {
        return Err(Miss::Mismatch);
    }
    let value = u32::try_from(value).map_err(|_| Miss::Range)?;
    let short = u16::try_from(value).ok().map(|value| i128::from(value.cast_signed()));
    let fits = |value: &i128| *value >= low && *value <= high;
    let found = match kind {
        Numeric::Int => Some(i128::from(value.cast_signed())),
        Numeric::Char | Numeric::Short => Some(i128::from(value.cast_signed())).filter(fits).or(short.filter(fits)),
        Numeric::Uchar | Numeric::Ushort | Numeric::Uint | Numeric::Longlong | Numeric::Ulonglong | Numeric::Float | Numeric::Double => Some(i128::from(value)).filter(fits),
    };
    found.map(|value| sixteen(kind, value)).ok_or(Miss::Range)
}

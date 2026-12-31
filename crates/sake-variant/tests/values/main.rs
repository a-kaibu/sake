//! 種類の変換と計算の性質。どの数も「10000 分の 1 の数」の整数で正確に持ち、答えをその整数の計算と比べる。
//! Windows 実機との照合は guest/varnumber.c・varadd.c・varcmp.c などの縦断試験。

use core::cmp::Ordering;

use proptest::prelude::*;
use sake_variant::amount::{Amount, Kind, Stored, Whole};
use sake_variant::calendar::{Month, civil, month_length};
use sake_variant::decimal::{Decimal, Precise};
use sake_variant::figure::styled;
use sake_variant::locale::Locale;
use sake_variant::math::compute::{Operand, computed, negated, wide_quotient};
use sake_variant::math::grade::{Grade, Sum};
use sake_variant::math::made::Made;
use sake_variant::math::order::ordered;
use sake_variant::{DISP_E_OVERFLOW, Refused};

mod reading;
mod sums;

/// 一つの通貨の中の刻みの数。
const UNIT: i128 = 10_000;

/// 正確な値の分かる数。
#[derive(Clone, Debug)]
struct Known {
    operand: Operand,
    /// 10000 倍した値。
    units: i128,
}

const fn known(grade: Grade, amount: Amount, units: i128) -> Known {
    Known { operand: Operand { grade, amount }, units }
}

/// 分母が 4 の実数。
fn quarters(count: i32) -> f64 {
    f64::from(count) * 0.25
}

fn units_of(count: i32) -> i128 {
    i128::from(count).saturating_mul(UNIT / 4)
}

/// 小さな数と、種類の端に近い数。
fn long() -> impl Strategy<Value = i32> {
    prop_oneof![any::<i32>(), -300..300i32, -33_000..33_000i32, Just(i32::MIN), Just(i32::MAX)]
}

const fn integer(grade: Grade, kind: Whole, value: i128) -> Known {
    known(grade, Amount::Whole(kind, value), value.saturating_mul(UNIT))
}

fn huge(value: i64) -> Known {
    integer(Grade::Huge, Whole::Huge, value.into())
}

/// 通貨に入る整数の端。
const EDGE: i64 = 922_337_203_685_477;

fn whole() -> impl Strategy<Value = Known> {
    prop_oneof![
        any::<u8>().prop_map(|value| integer(Grade::Byte, Whole::Byte, value.into())),
        any::<i16>().prop_map(|value| integer(Grade::Short, Whole::Short, value.into())),
        long().prop_map(|value| integer(Grade::Long, Whole::Long, value.into())),
        prop_oneof![any::<i64>(), -9..9i64, Just(i64::MIN), EDGE.saturating_sub(1)..=EDGE.saturating_add(1), EDGE.saturating_neg().saturating_sub(1)..=EDGE.saturating_neg().saturating_add(1)].prop_map(huge),
    ]
}

/// 単精度と倍精度のどちらでも正確な数。
fn real() -> impl Strategy<Value = Known> {
    prop_oneof![
        (-1_000_000..1_000_000i32).prop_map(|count| known(Grade::Single, Amount::Real(quarters(count), Precise::Seven), units_of(count))),
        long().prop_map(|count| known(Grade::Double, Amount::Real(quarters(count), Precise::Fifteen), units_of(count))),
    ]
}

fn money() -> impl Strategy<Value = Known> {
    prop_oneof![any::<i64>(), any::<i32>().prop_map(i64::from), -30_000..30_000i64, 1i64 << 31..1i64 << 34].prop_map(|value| known(Grade::Money, Amount::Money(value), value.into()))
}

fn decimal() -> impl Strategy<Value = Known> {
    (any::<bool>(), 0..=4u32, prop_oneof![0..1u128 << 40, 0..30_000u128]).prop_map(|(negative, scale, value)| {
        let size = value.cast_signed().saturating_mul(10_i128.saturating_pow(4_u32.saturating_sub(scale)));
        known(Grade::Decimal, Amount::Decimal(Decimal { negative, scale, value }), if negative { size.saturating_neg() } else { size })
    })
}

/// `value / by` に一番近い整数 (真ん中なら偶数)。
fn nearest(value: i128, by: i128) -> i128 {
    let (down, rest) = (value.div_euclid(by), value.rem_euclid(by));
    let up = match rest.saturating_mul(2).cmp(&by) {
        Ordering::Less => false,
        Ordering::Equal => down.rem_euclid(2) == 1,
        Ordering::Greater => true,
    };
    down.saturating_add(up.into())
}

/// 整数の種類の、端の値。
fn ends(kind: Whole) -> (i128, i128) {
    match kind {
        Whole::Tiny => (i8::MIN.into(), i8::MAX.into()),
        Whole::Byte => (0, u8::MAX.into()),
        Whole::Short => (i16::MIN.into(), i16::MAX.into()),
        Whole::Word => (0, u16::MAX.into()),
        Whole::Long | Whole::Int => (i32::MIN.into(), i32::MAX.into()),
        Whole::Dword | Whole::Uint => (0, u32::MAX.into()),
        Whole::Huge => (i64::MIN.into(), i64::MAX.into()),
        Whole::Wide => (0, u64::MAX.into()),
    }
}

/// 答えの種類の番号と、整数か通貨なら中身。
fn read(made: &Made) -> (u8, Option<i128>) {
    let [kind, rest @ ..] = &made.head[..] else { return (0, None) };
    assert!(rest.iter().all(|byte| *byte == 0), "{made:?}");
    let value = match (kind, &made.data[..]) {
        (0x11, [value, ..]) => Some(i128::from(*value)),
        (2, [low, high, ..]) => Some(i16::from_le_bytes([*low, *high]).into()),
        (3, data) => data.first_chunk().map(|bytes| i32::from_le_bytes(*bytes).into()),
        (0x14 | 6, data) => data.first_chunk().map(|bytes| i64::from_le_bytes(*bytes).into()),
        _ => None,
    };
    (*kind, value)
}

fn real_of(made: &Made) -> f64 {
    f64::from_bits(made.data.iter().take(8).rev().fold(0, |bits, byte| bits << 8 | u64::from(*byte)))
}

/// 整数の答えの種類。種類 `grade` から始めて、`value` の入る種類まで広げる。入らなければ `None` (倍精度)。
fn widened(grade: Grade, value: i128) -> Option<u8> {
    let kinds: &[(u8, Whole)] = match grade {
        Grade::Byte => &[(0x11, Whole::Byte), (2, Whole::Short), (3, Whole::Long)],
        Grade::Short => &[(2, Whole::Short), (3, Whole::Long)],
        Grade::Long => &[(3, Whole::Long)],
        Grade::Empty | Grade::Huge | Grade::Single | Grade::Double | Grade::Money | Grade::Date | Grade::Decimal => &[(0x14, Whole::Huge)],
    };
    let holds = |kind| {
        let (first, last) = ends(kind);
        (first..=last).contains(&value)
    };
    kinds.iter().find(|(_, kind)| holds(*kind)).map(|(number, _)| *number)
}

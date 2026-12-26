//! 種類の変換と計算の性質。どの数も「10000 分の 1 の数」の整数で正確に持ち、答えをその整数の計算と比べる。
//! Windows 実機との照合は guest/varnumber.c・varadd.c・varcmp.c などの縦断試験。

use core::cmp::Ordering;

use proptest::prelude::*;
use sake_variant::amount::{Amount, Kind, Stored, Whole};
use sake_variant::calendar::{Month, civil, month_length};
use sake_variant::decimal::{Decimal, Precise};
use sake_variant::figure::styled;
use sake_variant::locale::Locale;
use sake_variant::math::compute::{Operand, computed, negated};
use sake_variant::math::grade::{Grade, Sum};
use sake_variant::math::made::Made;
use sake_variant::math::order::ordered;
use sake_variant::{DISP_E_OVERFLOW, Refused};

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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    /// 日の数を年月日にして、その年月日までの日を年と月の長さから数え直すと戻る。月の長さは暦の規則どおり。
    #[test]
    fn a_day_counts_back_from_its_date(days in prop_oneof![0..4_000_000u64, 0..1u64 << 40], month in 0..15u64) {
        let (year, at, day) = civil(days);
        let leap = |year: u64| year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let length = |month: u64| match month {
            2 => if leap(year) { 29 } else { 28 },
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => 0,
        };
        prop_assert_eq!(month_length(Month { year, month }), length(month));
        prop_assert!((1..=12).contains(&at) && (1..=length(at)).contains(&day));
        let until = |year: u64| {
            let past = year.saturating_sub(1);
            past.saturating_mul(365).saturating_add(past / 4).saturating_sub(past / 100).saturating_add(past / 400)
        };
        let before: u64 = (1..at).map(length).sum();
        prop_assert_eq!(until(year).saturating_sub(until(1601)).saturating_add(before).saturating_add(day), days.saturating_add(1));
    }

    /// 小数点を替えた綴りは、替えた文字を点に戻すと、省かれた始めの 0 のほかは元の綴り。小数点の無い綴りは変わらない。
    #[test]
    fn a_styled_figure_keeps_its_digits(whole in "-?(0|[1-9][0-9]{0,3})", fraction in "[0-9]{1,4}", japanese in any::<bool>(), flags in prop_oneof![0..0x80u32, Just(0x1012), Just(0x2F00_0000), any::<u32>()]) {
        let locale = if japanese { Locale::Japanese } else { Locale::English };
        prop_assert_eq!(&styled(&whole, locale, flags), &whole);
        let made = styled(&format!("{whole}.{fraction}"), locale, flags);
        let head = made.strip_suffix(fraction.as_str()).unwrap();
        let mut letters = head.chars();
        prop_assert!(letters.next_back().is_some_and(|point| ".,:NDap金土781午".contains(point)));
        let kept = letters.as_str();
        prop_assert!(kept == whole || (matches!(whole.as_str(), "0" | "-0") && kept == whole.trim_end_matches('0')), "{made}");
        if flags & 0x2F00_0000 != 0 {
            prop_assert_eq!(made, format!("{whole}.{fraction}"));
        }
    }

    /// 整数への変換は、一番近い整数 (真ん中なら偶数) で、入らなければ範囲の外。
    #[test]
    fn whole_numbers_are_the_nearest(from in prop_oneof![real(), money(), decimal(), whole()], to in prop::sample::select(vec![Whole::Tiny, Whole::Byte, Whole::Short, Whole::Word, Whole::Long, Whole::Dword, Whole::Huge, Whole::Wide])) {
        let Known { operand: Operand { amount, .. }, units } = from;
        let mut value = nearest(units, UNIT);
        let (first, last) = ends(to);
        let mut copied = false;
        match &amount {
            // 同じ幅の整数の間は、ビットをそのまま写す。
            Amount::Whole(kind, _) => copied = ends(*kind).1.leading_zeros().abs_diff(last.leading_zeros()) <= 1,
            // 8 バイトの整数へは、上の語が 0 でない通貨は切り捨ててから 0 と反対の向きへ一つ進む。
            Amount::Money(money) if to == Whole::Huge && *money >> 32 != 0 => value = (units / UNIT).saturating_add(if units < 0 { -1 } else { 1 }),
            // 小数点の下の桁の無い DECIMAL は、符号の無い 8 バイトの整数へは符号を見ない。
            Amount::Decimal(Decimal { scale: 0, .. }) if to == Whole::Wide => value = value.saturating_abs(),
            Amount::Truth(_) | Amount::Real(..) | Amount::Money(_) | Amount::Decimal(_) | Amount::Text(_) => {}
        }
        let mask = last.saturating_sub(first);
        let expected = if copied || (first..=last).contains(&value) { Ok(Stored::Bits(u64::try_from(value & mask).unwrap())) } else { Err(Refused::Overflow) };
        prop_assert_eq!(amount.to(Kind::Whole(to)), expected);
    }

    /// 通貨と倍精度への変換は正確で、入らない整数は範囲の外。
    #[test]
    fn money_and_doubles_hold_the_value(from in prop_oneof![real(), money(), decimal(), whole()]) {
        let Known { operand: Operand { amount, .. }, units } = from;
        // VT_I8 だけは、通貨の整数の部分の最大より一つ手前まで。
        let edge = matches!(&amount, Amount::Whole(Whole::Huge, value) if value.unsigned_abs() == u128::from(EDGE.unsigned_abs()));
        let expected = i64::try_from(units).ok().filter(|_| !edge).ok_or(Refused::Overflow);
        prop_assert_eq!(amount.money(), expected);
        prop_assert_eq!(amount.to(Kind::Money), expected.map(|money| Stored::Bits(money.cast_unsigned())));
        if let (Amount::Real(..), Ok(Stored::Bits(bits))) = (&amount, amount.to(Kind::Double)) {
            prop_assert_eq!(f64::from_bits(bits) * 4.0, f64::from(i32::try_from(units / (UNIT / 4)).unwrap()));
        }
        prop_assert_eq!(amount.to(Kind::Truth), Ok(Stored::Bits(if units == 0 { 0 } else { 0xFFFF })));
    }

    /// 細かい実数の通貨は、10000 倍に一番近い整数 (真ん中なら偶数)。
    #[test]
    fn money_rounds_a_real_to_even(count in -200_000..200_000i32, by in 0..12u32) {
        let by = 1_i32.wrapping_shl(by);
        let amount = Amount::Real(f64::from(count) / f64::from(by), Precise::Fifteen);
        prop_assert_eq!(amount.money().map(i128::from), Ok(nearest(i128::from(count).saturating_mul(UNIT), by.into())));
    }

    /// 整数の和・差・積は正確で、答えの種類は入る一番狭いもの。どれにも入らなければ倍精度の計算。
    #[test]
    fn whole_sums_are_exact((left, right) in prop_oneof![20 => (whole(), whole()), 1 => Just((huge(i64::MIN), huge(-1)))], sum in prop::sample::select(vec![Sum::Add, Sum::Subtract, Sum::Multiply])) {
        let (a, b) = (left.units / UNIT, right.units / UNIT);
        let mut value = match sum {
            Sum::Add => a.saturating_add(b),
            Sum::Subtract => a.saturating_sub(b),
            Sum::Multiply | Sum::Divide | Sum::Whole | Sum::Rest => a.saturating_mul(b),
        };
        let grade = left.operand.grade.max(right.operand.grade);
        // VT_I8 の、ちょうど 2 の 63 乗の積は最小になる。
        if sum == Sum::Multiply && grade == Grade::Huge && value == 1 << 63 {
            value = value.saturating_neg();
        }
        let made = computed(sum, &left.operand, &right.operand).unwrap();
        if let Some(kind) = widened(grade, value) {
            prop_assert_eq!(read(&made), (kind, Some(value)));
        } else {
            let real = |amount: &Amount| match amount.to(Kind::Double) {
                Ok(Stored::Bits(bits)) => f64::from_bits(bits),
                other => panic!("{other:?}"),
            };
            let (a, b) = (real(&left.operand.amount), real(&right.operand.amount));
            let expected = match sum {
                Sum::Add => a + b,
                Sum::Subtract => a - b,
                Sum::Multiply | Sum::Divide | Sum::Whole | Sum::Rest => a * b,
            };
            prop_assert_eq!((read(&made).0, real_of(&made).to_bits()), (5, expected.to_bits()));
        }
    }

    /// 通貨の和と差は正確で、整数との積も正確。入らなければ範囲の外で、VT_I8 との積は回った値が残る。
    #[test]
    fn money_sums_are_exact((left, other) in prop_oneof![20 => (money(), prop_oneof![money(), whole()]), 1 => Just((known(Grade::Money, Amount::Money(i64::MIN), i64::MIN.into()), huge(1)))], add in any::<bool>()) {
        let right = other.operand.amount.money().map(i128::from);
        let total = right.and_then(|right| {
            let total = if add { left.units.saturating_add(right) } else { left.units.saturating_sub(right) };
            i64::try_from(total).map(i128::from).map_err(|_| Refused::Overflow)
        });
        let made = computed(if add { Sum::Add } else { Sum::Subtract }, &left.operand, &other.operand);
        prop_assert_eq!(made.map(|made| read(&made)), total.map(|total| (6, Some(total))));
        if let Amount::Whole(kind, times) = other.operand.amount {
            let product = left.units.saturating_mul(times);
            let made = computed(Sum::Multiply, &left.operand, &other.operand);
            if kind == Whole::Huge {
                let rest = i64::try_from(left.units).unwrap().wrapping_mul(i64::try_from(times).unwrap());
                let fits = product.unsigned_abs() < 1 << 63;
                let failed = Made { head: vec![0; 4], data: rest.to_le_bytes().to_vec(), answer: DISP_E_OVERFLOW };
                prop_assert_eq!(&Made::failure(DISP_E_OVERFLOW, &rest.to_le_bytes()), &failed);
                prop_assert_eq!(made, Ok(if fits { Made::value(6, &rest.to_le_bytes()) } else { failed }));
            } else {
                let expected = i64::try_from(product).map(|product| (6, Some(product.into()))).map_err(|_| Refused::Overflow);
                prop_assert_eq!(made.map(|made| read(&made)), expected);
            }
        }
    }

    /// DECIMAL の積は、96 ビットと小数点の下 28 桁に入る一番多い桁へ、正確な積を一度だけ丸めたもの。
    #[test]
    fn a_decimal_product_rounds_once(left in (any::<bool>(), 0..=28u32, prop_oneof![0..1u128 << 60, 0..99u128]), right in (any::<bool>(), 0..=28u32, prop_oneof![0..1u128 << 60, 0..99u128])) {
        let operand = |(negative, scale, value)| Operand { grade: Grade::Decimal, amount: Amount::Decimal(Decimal { negative, scale, value }) };
        let product = i128::try_from(left.2.saturating_mul(right.2)).unwrap();
        let scale = left.1.saturating_add(right.1);
        let narrow = u32::try_from(left.2).is_ok() && u32::try_from(right.2).is_ok();
        let expected = if (narrow && scale > 47) || (!narrow && product == 0) {
            Ok(Decimal { negative: false, scale: 0, value: 0 })
        } else {
            let places = (0..=scale.min(28)).rev().map(|places| (places, nearest(product, 10_i128.saturating_pow(scale.saturating_sub(places))))).find(|(_, value)| *value < 1 << 96);
            places.map(|(scale, value)| Decimal { negative: left.0 != right.0, scale, value: value.cast_unsigned() }).ok_or(Refused::Overflow)
        };
        prop_assert_eq!(computed(Sum::Multiply, &operand(left), &operand(right)), expected.map(Made::decimal));
    }

    /// 順は、種類が違っても値の順。左右を入れ替えると逆になる。
    #[test]
    fn numbers_order_by_their_values(left in prop_oneof![real(), money(), decimal(), whole()], right in prop_oneof![real(), money(), decimal(), whole()]) {
        let grades = [left.operand.grade, right.operand.grade];
        let has = |grade: Grade| grades.contains(&grade);
        // 倍精度で表せない VT_I8 は、実数との比較で丸まる。
        let rounds = (has(Grade::Double) || has(Grade::Single)) && !has(Grade::Money) && !has(Grade::Decimal);
        let exact = |known: &Known| if rounds && known.operand.grade == Grade::Huge { known.units.unsigned_abs() < UNIT.unsigned_abs() << 53 } else { true };
        // 倍精度と単精度は単精度で比べる。
        let single = has(Grade::Double) && has(Grade::Single) && [&left, &right].iter().any(|known| known.units.unsigned_abs() >= UNIT.unsigned_abs() << 22);
        let order = ordered(&left.operand, &right.operand);
        let outside = has(Grade::Money) && !has(Grade::Decimal) && [&left, &right].iter().any(|known| known.operand.grade == Grade::Huge && known.operand.amount.money().is_err());
        if outside {
            prop_assert_eq!(order, Err(Refused::Overflow));
        } else if exact(&left) && exact(&right) && !single {
            prop_assert_eq!(order, Ok(left.units.cmp(&right.units)));
        }
        prop_assert_eq!(ordered(&right.operand, &left.operand), order.map(Ordering::reverse));
    }

    /// 符号を返した値は、足すと 0 になる値。種類は入る一番狭いもの。
    #[test]
    fn a_negated_value_is_the_opposite(from in prop_oneof![real(), money(), decimal(), whole()]) {
        let Known { operand, units } = from;
        let bits = match &operand.amount {
            Amount::Real(value, _) if operand.grade == Grade::Single => match operand.amount.to(Kind::Single) {
                Ok(Stored::Bits(bits)) => bits,
                other => panic!("{value} {other:?}"),
            },
            Amount::Real(value, _) => value.to_bits(),
            Amount::Whole(..) | Amount::Truth(_) | Amount::Money(_) | Amount::Decimal(_) | Amount::Text(_) => 0,
        };
        let made = negated(&operand, bits);
        match &operand.amount {
            Amount::Whole(_, value) => {
                let made = made.unwrap();
                if let Some(kind) = widened(operand.grade, value.saturating_neg()) {
                    prop_assert_eq!(read(&made), (kind, Some(value.saturating_neg())));
                } else {
                    prop_assert_eq!((read(&made).0, real_of(&made)), (5, -(f64::from(i32::try_from(value >> 32).unwrap()) * 4_294_967_296.0 + f64::from(u32::try_from(value & 0xFFFF_FFFF).unwrap()))));
                }
            }
            Amount::Money(money) => prop_assert_eq!(made.map(|made| read(&made)), money.checked_neg().map(|money| (6, Some(money.into()))).ok_or(Refused::Overflow)),
            Amount::Decimal(decimal) => prop_assert_eq!(made, Ok(Made::decimal(Decimal { negative: !decimal.negative, ..*decimal }))),
            Amount::Real(..) | Amount::Truth(_) | Amount::Text(_) => {
                let made = made.unwrap();
                let opposite = if operand.grade == Grade::Single { f64::from(f32::from_le_bytes(*made.data.first_chunk().unwrap())) } else { real_of(&made) };
                prop_assert_eq!(opposite * 4.0, -f64::from(i32::try_from(units / (UNIT / 4)).unwrap()));
            }
        }
    }
}

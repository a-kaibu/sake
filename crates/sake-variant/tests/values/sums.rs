//! 数の足し引き・掛け算・比べ方・符号の反転。

use super::*;

proptest! {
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

    /// x64 の 0 で割った商は、割られる数が 0 の時だけ範囲の外のまま。
    #[test]
    fn a_zero_divisor_on_a_wide_word(dividend in -9_i16..9, divisor in -9_i16..9) {
        let short = |value: i16| Operand { grade: Grade::Short, amount: Amount::Whole(Whole::Short, value.into()) };
        let expected = if divisor == 0 && dividend != 0 { Refused::DivideByZero } else { Refused::Overflow };
        prop_assert_eq!(wide_quotient(Refused::Overflow, &short(dividend), &short(divisor)), expected);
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

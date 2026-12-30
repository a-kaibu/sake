//! 日付と数の読み方と、別の種類への直し方。

use super::*;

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
}

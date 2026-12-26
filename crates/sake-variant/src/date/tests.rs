//! 日時の数の整数の部分と暦の日の、全ての日の試験。

use super::{FIRST_DAY, calendar, day};

/// 使える全ての日で、暦の日にして戻せば元の日の数。前後の外の日は暦の日にならない。
#[test]
fn every_day_goes_and_comes_back() {
    let last = day(9999, 12, 31).unwrap();
    for days in FIRST_DAY..=last {
        let (year, month, date) = calendar(days).unwrap();
        assert_eq!(day(year, month, date), Some(days));
    }
    assert_eq!(calendar(FIRST_DAY), day(100, 1, 1).map(|_| (100, 1, 1)));
    assert_eq!(calendar(last), Some((9999, 12, 31)));
    for outside in [i64::MIN, FIRST_DAY - 1, last + 1, i64::MAX] {
        assert_eq!(calendar(outside), None);
    }
}

mod roundtrip {
    use crate::date::{read, show};
    use crate::locale::Locale;
    use proptest::prelude::*;

    fn locale() -> impl Strategy<Value = Locale> {
        prop_oneof![Just(Locale::English), Just(Locale::Japanese)]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2000))]

        /// 秒で表せる日時の数は、文字列にして読み戻せば同じ数。日が負でも 0 でも同じ。
        #[test]
        fn a_shown_date_reads_back(days in -657_434_i32..=2_958_465, seconds in 0_u32..86_400, locale in locale()) {
            let value = super::super::serial(days, seconds);
            let text: Vec<u16> = show(value, locale).expect("暦の中").encode_utf16().collect();
            // 0 の日は時刻だけを書き、読むと同じ 0 の日になる。
            prop_assert_eq!(read(&text, locale, 2000), Ok(value));
        }
    }
}

use proptest::prelude::*;

use super::{SIZE, Tm, broken_down, seconds, timegm};

proptest! {
    #[test]
    fn a_time_is_broken_down_and_put_back(time in -60_000_000_000_i64..60_000_000_000) {
        let tm = broken_down(time).unwrap();
        prop_assert_eq!(seconds(&tm), time);
        prop_assert!((0..12).contains(&tm.month) && (1..32).contains(&tm.day) && (0..366).contains(&tm.yearday));
        // (次の日の曜日は一つ後)
        let tomorrow = broken_down(time.wrapping_add(86_400)).unwrap();
        prop_assert_eq!(tomorrow.weekday, tm.weekday.wrapping_add(1) % 7);
        prop_assert!(tomorrow.yearday == tm.yearday.wrapping_add(1) || tomorrow.yearday == 0);
    }

    #[test]
    fn an_extra_second_is_one_later(time in -60_000_000_000_i64..60_000_000_000, extra in -100_000_i32..100_000) {
        let mut tm = broken_down(time).unwrap();
        tm.second = tm.second.wrapping_add(extra);
        prop_assert_eq!(seconds(&tm), time.wrapping_add(i64::from(extra)));
    }

    #[test]
    fn a_structure_is_read_back(words: [i32; 9], offset: i64, zone: u64) {
        let [second, minute, hour, day, month, year, weekday, yearday, summer] = words;
        let tm = Tm { second, minute, hour, day, month, year, weekday, yearday, summer, offset };
        let bytes: [u8; SIZE] = tm.write(zone).try_into().unwrap();
        prop_assert_eq!(Tm::read(&bytes), tm);
    }

    #[test]
    fn a_time_before_1900_is_refused(time in -60_000_000_000_i64..60_000_000_000) {
        let tm = broken_down(time).unwrap();
        prop_assert_eq!(timegm(&tm), (time >= -2_208_988_800).then_some(time));
        // (1900 年の始まりから秒の欄だけで前後に外れる分は受ける)
        let start = broken_down(-2_208_988_800).unwrap();
        let second = i32::try_from(time % 100_000).unwrap();
        let moved = Tm { second, ..start };
        prop_assert_eq!(timegm(&moved), Some(seconds(&moved)));
    }
}

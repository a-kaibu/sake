//! 時差の変換の性質。

use proptest::prelude::*;

use super::{CutDay, DYNAMIC_LEN, FIXED_ZONES, Summer, Way, Zone, ZONE_INFO_LEN, cut_at, cut_day, cut_ticks, dynamic_info, in_summer, key_name, named_bias, plain_info, shifted, ticks_of, year_of, zone_info, zone_names};
use crate::codepage::CodePage;
use crate::files::dostime::from_fields;

#[test]
fn cuts_fall_on_the_named_weekday() {
    for (cut, year, expected) in [
        ([0, 3, 0, 2, 2, 0, 0, 0], 2026, Some([2026, 3, 0, 8, 2, 0, 0, 0])),
        ([0, 10, 0, 5, 2, 0, 0, 0], 2026, Some([2026, 10, 0, 25, 2, 0, 0, 0])),
        ([0, 10, 7, 1, 2, 0, 0, 0], 2026, Some([2026, 10, 0, 4, 2, 0, 0, 0])),
        ([0, 2, 0, 5, 2, 0, 0, 0], 2032, Some([2032, 2, 0, 29, 2, 0, 0, 0])),
        ([0, 13, 0, 1, 2, 0, 0, 0], 2026, None),
        ([0, 10, 0, 6, 2, 0, 0, 0], 2026, None),
        ([2025, 10, 0, 20, 2, 0, 0, 0], 2026, Some([2025, 10, 0, 20, 2, 0, 0, 0])),
    ] {
        assert_eq!(cut_ticks(&cut, year), expected.as_ref().and_then(|fields| from_fields(fields)), "{cut:?}");
    }
    assert_eq!(from_fields(&[2026, 12, 0, 31, 23, 59, 59, 999]).map(year_of), Some(2026));
}

proptest! {
    /// 書いた決まりは読み戻せ、夏時間の無い決まりはどの時刻でも Bias だけを使い、逆向きに変えると元に戻る。
    #[test]
    fn a_fixed_zone_goes_there_and_back(bias in -14_i32 * 60..14 * 60, year in 1602_u64..3000, month in 1_u64..13, day in 1_u64..29) {
        let zone = Zone::of(&plain_info(bias));
        prop_assert_eq!(zone, Zone::fixed(bias));
        let fields = [year, month, 0, day, 12, 0, 0, 0];
        let ticks = from_fields(&fields);
        prop_assert_eq!(ticks.map(year_of), Some(year));
        let local = zone.converted(Way::ToLocal, &fields);
        prop_assert_eq!(local, ticks.and_then(|ticks| shifted(ticks, bias, Way::ToLocal)));
        prop_assert_eq!(local.and_then(|local| shifted(local, bias, Way::ToUtc)), ticks);
        prop_assert_eq!(ticks.and_then(|ticks| zone.bias_at(Way::ToUtc, &fields, ticks)), Some(bias));
    }

    /// 鍵の名前のある時差は、その名前から同じ時差に戻る。無い時差の名前は空。
    #[test]
    fn a_keyed_zone_is_found_by_its_name(bias in -900_i32..900) {
        let info = dynamic_info(bias, CodePage::Western);
        let bytes: Option<&[u8; DYNAMIC_LEN]> = info.as_slice().try_into().ok();
        let key = bytes.map(key_name);
        let known = FIXED_ZONES.iter().any(|(zone, _)| *zone == bias);
        prop_assert_eq!(key.as_ref().map(|key| !key.is_empty()), Some(known));
        prop_assert_eq!(key.and_then(|key| named_bias(&key)).map(|(zone, _)| zone), known.then_some(bias));
    }

    /// 切り替えの日は月の中にあり、夏の期間は切り替えの前後で分かれ、欄は置いた位置から読まれる。
    #[test]
    fn cuts_stay_inside_the_month(weekday in 0_u64..8, week in 0_u64..7, first in 0_u64..7, length in 28_u64..32, standard in any::<i64>(), daylight in any::<i64>(), at in any::<i64>(), words in any::<[[u8; 4]; 6]>(), bias in any::<i32>()) {
        let found = cut_day(CutDay { weekday, week, first, length });
        prop_assert_eq!(found.is_some(), (1..=5).contains(&week));
        prop_assert!(found.is_none_or(|day| day >= 1 && day <= length));
        let summer = in_summer(Summer { standard, daylight }, at);
        prop_assert_eq!(summer, if daylight < standard { daylight <= at && at < standard } else { at < standard || daylight <= at });
        prop_assert_eq!(cut_at(&words, 6), [0; 8]);
        prop_assert_eq!(ticks_of(bias) == 0, bias.wrapping_mul(60) == 0);
        prop_assert_eq!(cut_ticks(&[0, 13, weekday, week, 0, 0, 0, 0], 2026), None);
    }
}

const _: usize = ZONE_INFO_LEN;

proptest! {
    /// 名前は鍵の名前のある時差にだけ、どちらの言語にも付き、欄に終わりの 0 を残して収まり、決まりの値は変わらない。
    #[test]
    fn the_names_follow_the_key(bias in -900_i32..900, japanese in any::<bool>()) {
        let page = if japanese { CodePage::Japanese } else { CodePage::Western };
        let names = zone_names(bias, page);
        prop_assert_eq!(names.is_some(), FIXED_ZONES.iter().any(|(zone, _)| *zone == bias));
        prop_assert!(names.as_ref().is_none_or(|(standard, daylight)| standard.encode_utf16().count() < 32 && daylight.encode_utf16().count() < 32));
        let info = zone_info(bias, page);
        prop_assert_eq!(Zone::of(&info), Zone::fixed(bias));
        prop_assert_eq!(info.get(4..6) != Some(&[0, 0]), names.is_some());
    }
}

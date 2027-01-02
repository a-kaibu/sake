//! FILETIME の計算の性質。

use proptest::prelude::*;

use super::{SECOND, Times, calendar, file_time, order_of, to_local, to_utc, today};
use sake_variant::calendar::{DAY_SECONDS, civil};
use crate::files::dostime::from_fields;

proptest! {
    #[test]
    fn a_day_is_the_civil_date_of_its_seconds(days in 0_u64..100_000, of_day in 0_u64..DAY_SECONDS) {
        let ticks = days.saturating_mul(DAY_SECONDS).saturating_add(of_day).saturating_mul(SECOND);
        prop_assert_eq!(today(ticks, 0), civil(days));
    }

    /// 地方時と世界時は往復し、順序は比べた通りで、書く 8 バイトは読み戻せる。
    #[test]
    fn file_times_go_there_and_back(first in any::<u64>(), second in any::<u64>(), bias in any::<i32>()) {
        prop_assert_eq!(to_local(to_utc(first, bias), bias), first);
        prop_assert_eq!(to_utc(to_local(first, bias), bias), first);
        let answer = order_of(Times { first, second }).cast_signed();
        prop_assert_eq!(answer, match first.cmp(&second) { core::cmp::Ordering::Less => -1, core::cmp::Ordering::Equal => 0, core::cmp::Ordering::Greater => 1 });
        prop_assert_eq!(u64::from_le_bytes(file_time(first)), first);
    }

    /// 暦の欄は、ミリ秒より下を切り捨てた同じ時刻に戻る。
    #[test]
    fn calendar_fields_name_the_same_time(ticks in 0_u64..2_000_000_000_000_000_000) {
        let mut fields = [0_u64; 8];
        for (field, pair) in fields.iter_mut().zip(calendar(ticks).as_chunks::<2>().0) {
            *field = u64::from(u16::from_le_bytes(*pair));
        }
        prop_assert_eq!(from_fields(&fields), Some(ticks.saturating_sub(ticks % 10_000)));
    }
}

proptest! {
    /// 経過時間は 100 ナノ秒の単位で書く。NULL の出力先は ERROR_INVALID_PARAMETER。
    #[test]
    fn the_unbiased_time_counts_tenths(millis in 0_u64..1_u64 << 40, null in any::<bool>()) {
        let mut memory = crate::testing::Bytes::default();
        let out = sake_winapi::guest::Va::new(if null { 0 } else { 0x1000 });
        let state = super::calls::Unbiased { millis, guest: sake_winapi::guest::Guest::sole(&mut memory) };
        let answer = super::calls::query_unbiased_interrupt_time(state, (out,))?;
        prop_assert_eq!(answer.value, u32::from(!null));
        if !null {
            let read = sake_winapi::guest::Guest::sole(&mut memory).read::<8>(out).map(u64::from_le_bytes)?;
            prop_assert_eq!(read, millis.saturating_mul(10_000));
        }
    }
}

//! FILETIME の計算の性質。

use proptest::prelude::*;

use super::{Times, calendar, file_time, order_of, to_local, to_utc};
use crate::files::dostime::from_fields;

proptest! {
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

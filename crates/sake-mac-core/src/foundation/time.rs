//! `CFAbsoluteTime` (2001 年の始めからの秒) の計算。

use core::time::Duration;

/// 1970 年の始めから 2001 年の始めまでの秒。
pub const REFERENCE: i64 = 978_307_200;

/// 1970 年の始めから `since_unix` 経った時刻の `CFAbsoluteTime`。
#[must_use]
pub fn absolute_time(since_unix: Duration) -> f64 {
    since_unix.as_secs_f64() - 978_307_200.0
}

#[cfg(test)]
mod tests {
    use super::{Duration, REFERENCE, absolute_time};
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn counts_from_2001(seconds in 0_u64..4_000_000_000) {
            // (整数の引き算は別の道)
            let expected = i64::try_from(seconds).expect("small").wrapping_sub(REFERENCE);
            let answer = absolute_time(Duration::from_secs(seconds));
            prop_assert_eq!(format!("{answer:.0}"), expected.to_string());
        }
    }
}

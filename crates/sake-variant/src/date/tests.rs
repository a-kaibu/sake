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

//! 暦に在る日だけを受け取ること。日の数の値は、全ての日を試す試験 (tests.rs) と、guest/vardate.c と guest/varday.c の縦断試験。

use super::day;

/// 任意の年・月・日で、日の数になるのは 100 年から 9999 年の暦に在る日だけ。
#[kani::proof]
#[kani::unwind(13)]
fn oleaut_date_days() {
    let (year, month, date): (u64, u64, u64) = (kani::any(), kani::any(), kani::any());
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        2 => 28 + u64::from(leap),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let known = (100..=9999).contains(&year) && (1..=12).contains(&month) && (1..=last).contains(&date);
    assert_eq!(day(year, month, date).is_some(), known);
}

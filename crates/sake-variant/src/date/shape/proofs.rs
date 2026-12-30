//! 世紀の補い方と、時刻の秒の性質。Windows 実機との照合は guest/varday.c の縦断試験。

use super::Half;
use super::parts::{century, seconds};

/// 全ての年で、二桁の年だけが 1950 年から 2049 年へ移り、下の二桁は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_date_century() {
    let year: u32 = kani::any();
    let found = century(year);
    if year < 100 {
        assert!((1950..=2049).contains(&found));
        assert_eq!(found % 100, year);
    } else {
        assert_eq!(found, year);
    }
}

/// 全ての時・分・秒と印で、時計に在る時刻だけが一日の中の秒になる。12 時までの時の前後は印で決まる。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_date_seconds() {
    let clock: [u32; 3] = kani::any();
    let half = match kani::any::<u8>() {
        0 => None,
        1 => Some(Half::Morning),
        _ => Some(Half::Afternoon),
    };
    let [hour, minute, second] = clock;
    let known = hour <= 23 && minute <= 59 && second <= 59;
    assert_eq!(seconds(clock, half).is_some(), known);
    if let Some(found) = seconds(clock, half) {
        assert!(found < 86_400);
        assert_eq!(found % 60, second);
        assert_eq!(found / 60 % 60, minute);
        let shown = found / 3600;
        assert_eq!(shown % 12, hour % 12);
        if hour <= 12 && half.is_some() {
            assert_eq!(shown >= 12, half == Some(Half::Afternoon));
        } else {
            assert_eq!(shown, hour);
        }
    }
}

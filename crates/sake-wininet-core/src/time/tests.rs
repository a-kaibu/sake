use proptest::prelude::*;

use super::{Reading, fields_of, parse};

/// 2026-12-31 04:24:57 UTC。
const NOW: u64 = 134_432_870_970_000_000;

fn read(text: &str) -> Reading {
    parse(text.as_bytes(), NOW)
}

fn fields(fields: [u16; 8]) -> Reading {
    Reading::Read { fields, valid: true }
}

#[test]
fn dates_are_read_like_windows() {
    let today = fields_of(NOW);
    let [.., hour, minute, second, _] = today;
    let cases = [
        ("", fields(today)),
        ("garbage", fields(today)),
        ("Mon,", fields(today)),
        ("x", Reading::Unknown),
        ("Xyz, 5 Feb 2021", Reading::Unknown),
        ("Mon, 5", fields([2000, 0, 1, 5, hour, minute, second, 0])),
        ("Mon, 5 Feb", fields([2000, 2, 1, 5, hour, minute, second, 0])),
        ("Mon, 5 Feb 2021", fields([2021, 2, 1, 5, 0, 0, 0, 0])),
        ("Mon, 5 Feb 2021 6:7:8 +0900", fields([2021, 2, 1, 5, 6, 7, 8, 0])),
        ("Mon Feb  5 06:07:08 2021", fields([2021, 2, 1, 5, 6, 7, 8, 0])),
        ("Monday, 05-Feb-21 06:07:08 GMT", fields([2021, 2, 1, 5, 6, 7, 8, 0])),
        ("Mon 2 5 2021", fields([2021, 5, 1, 2, 0, 0, 0, 0])),
        ("Feb 5 2021", fields([2000, 2021, 2, 5, hour, minute, second, 0])),
        ("Mon, 5 Feb 79", fields([2079, 2, 1, 5, 0, 0, 0, 0])),
        ("Mon, 5 Feb 80", fields([1980, 2, 1, 5, 0, 0, 0, 0])),
        ("Mon, 5 Feb 65536", fields([2000, 2, 1, 5, 0, 0, 0, 0])),
        ("Mon, 5th Feb 2021", Reading::Read { fields: [2002, 4, 1, 5, 2021, 0, 0, 0], valid: false }),
        ("Mon, 5 Feb 2021 gmt", Reading::Read { fields: [2021, 2, 1, 5, 65533, 0, 0, 0], valid: false }),
        ("Mon, 99 Feb 2021", Reading::Read { fields: [2021, 2, 1, 99, 0, 0, 0, 0], valid: false }),
    ];
    for (text, expected) in cases {
        assert_eq!(read(text), expected, "{text}");
    }
}

proptest! {
    #[test]
    fn the_fields_of_a_time_are_a_date(now in 0..2_000_000_000_000_000_000_u64) {
        let [year, month, weekday, day, hour, minute, second, millisecond] = fields_of(now);
        prop_assert!(year >= 1601 && (1..=12).contains(&month) && weekday < 7 && (1..=31).contains(&day));
        prop_assert!(hour < 24 && minute < 60 && second < 60 && millisecond < 1000);
    }

    #[test]
    fn any_text_reads_without_panic(text in prop::collection::vec(any::<u8>(), 0..80), now in any::<u64>()) {
        let reading = parse(&text, now);
        let known = matches!(reading, Reading::Read { .. } | Reading::Unknown);
        prop_assert!(known);
    }
}

use proptest::prelude::*;

use super::{Request, parse};
use crate::calendar::{Tm, Zoned, broken_down, format};

proptest! {
    #[test]
    fn never_reads_past_the_text(text in "[-+ :/0-9A-Za-z\t\n]{0,24}", pattern in "([-+ :/a-z]|%[a-zA-Z%]){0,8}") {
        let request = Request { text: text.as_bytes(), pattern: pattern.as_bytes() };
        let parsed = parse(request, Tm::default());
        prop_assert!(parsed.used.is_none_or(|used| used <= text.len()));
        prop_assert_eq!(parse(request, Tm::default()), parsed);
    }

    #[test]
    fn any_fields_can_be_filled(words: [i32; 9], offset: i64, text in "(GMT|UTC|[-+]?[0-9]{1,5}| )", pattern in "%[a-zA-Z%]") {
        let [second, minute, hour, day, month, year, weekday, yearday, summer] = words;
        let tm = Tm { second, minute, hour, day, month, year, weekday, yearday, summer, offset };
        let parsed = parse(Request { text: text.as_bytes(), pattern: pattern.as_bytes() }, tm);
        prop_assert!(parsed.used.is_none_or(|used| used <= text.len()));
    }

    #[test]
    fn what_strftime_writes_is_read_back(time in 0_i64..250_000_000_000, way in 0..5_usize) {
        let tm = broken_down(time).unwrap();
        let pattern: &[u8] = [&b"%Y-%m-%d %H:%M:%S"[..], b"%c", b"%A %d %B %Y %I:%M:%S %p", b"%Y %j %T", b"%s"][way];
        let text = format(pattern, Zoned { tm, zone: Some(b"UTC") });
        let parsed = parse(Request { text: &text, pattern }, Tm::default());
        prop_assert_eq!(parsed.used, Some(text.len()));
        prop_assert_eq!(parsed.tm, tm);
    }

    #[test]
    fn a_zone_offset_is_taken_away(time in 0_i64..4_000_000_000, hours in 0_i64..100, minutes in 0_i64..100, west: bool) {
        let tm = broken_down(time).unwrap();
        let mut text = format(b"%Y-%m-%d %H:%M:%S ", Zoned { tm, zone: Some(b"") });
        text.extend_from_slice(format!("{}{hours:02}{minutes:02}", if west { '-' } else { '+' }).as_bytes());
        let parsed = parse(Request { text: &text, pattern: b"%Y-%m-%d %H:%M:%S %z" }, Tm::default());
        let ahead = hours.wrapping_mul(3600).wrapping_add(minutes.wrapping_mul(60));
        let east = if west { ahead.wrapping_neg() } else { ahead };
        prop_assert_eq!(parsed.tm, broken_down(time.wrapping_sub(east)).unwrap());
        prop_assert!(parsed.universal);
    }
}

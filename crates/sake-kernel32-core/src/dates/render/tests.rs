use proptest::prelude::*;

use super::super::calendar::{KINDS, Region, texts};
use super::{Date, DateStyle, Language, Omit, Piece, Time, pieces};

#[test]
fn weekdays_and_eras_follow_the_calendar() {
    let date = |year, month, day| Date { year, month, day };
    for (day, weekday, era) in [
        (date(2026, 1, 5), 0, (0, Some(8))),
        (date(2019, 5, 1), 2, (0, Some(1))),
        (date(2019, 4, 30), 1, (1, Some(31))),
        (date(1989, 1, 7), 5, (2, Some(64))),
        (date(1926, 12, 24), 4, (3, Some(15))),
        (date(1912, 7, 29), 0, (4, Some(45))),
        (date(1867, 12, 31), 1, (4, None)),
    ] {
        assert_eq!((day.weekday(), day.era()), (weekday, era), "{day:?}");
    }
}

#[test]
fn skipping_eats_pairs_after_a_quote() {
    let time = Time { hour: 13, minute: 45, second: 59 };
    let without_seconds = Omit { minutes: false, seconds: true, marker: false };
    for (format, expected) in [
        ("hmmss'C'tt'G'", "145PMG"),
        ("hmmss'CC'tt'G'", "145PG"),
        ("hmmss'CC't'G'", "145"),
        ("hmmss'C' tt'G'", "145 PG"),
        ("hmmss 'C'tt'G'", "145 PMG"),
        ("hmm'C''D'ss'C''D'tt'G'", "145CDPG"),
    ] {
        let format: Vec<u16> = format.encode_utf16().collect();
        assert_eq!(time.render(&format, Language::English, false, without_seconds), expected.encode_utf16().collect::<Vec<u16>>());
    }
}

#[test]
fn quotes_and_runs_split_the_format() {
    let split = |text: &str| pieces(&text.encode_utf16().collect::<Vec<u16>>(), b"dM");
    assert_eq!(split("ddM"), [Piece::Field(0x64, 2), Piece::Field(0x4D, 1)]);
    assert_eq!(split("'d''M' d"), [Piece::Open, Piece::Quoted(0x64), Piece::Quoted(0x27), Piece::Quoted(0x4D), Piece::Plain(0x20), Piece::Field(0x64, 1)]);
    assert_eq!(split("''d''"), [Piece::Open, Piece::Field(0x64, 1), Piece::Open]);
    assert_eq!(split("'d"), [Piece::Open, Piece::Quoted(0x64)]);
    assert_eq!(split(""), []);
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 暦に在る日付 (28 日まで)。
fn dates() -> impl Strategy<Value = Date> {
    (1601_u64..=30827, 1_u64..=12, 1_u64..=28).prop_map(|(year, month, day)| Date { year, month, day })
}

fn times() -> impl Strategy<Value = Time> {
    (0_u64..24, 0_u64..60, 0_u64..=60).prop_map(|(hour, minute, second)| Time { hour, minute, second })
}

const KEEP: Omit = Omit { minutes: false, seconds: false, marker: false };

/// 数だけの書式で書いた文字を、数の並びに読み戻す。
fn numbers(units: &[u16]) -> Vec<u64> {
    units
        .split(|unit| !(0x30..=0x39).contains(unit))
        .filter(|part| !part.is_empty())
        .map(|part| part.iter().fold(0_u64, |number, unit| number.saturating_mul(10).saturating_add(u64::from(*unit).saturating_sub(0x30))))
        .collect()
}

proptest! {
    #[test]
    fn numeric_dates_read_back(date in dates()) {
        let text = date.render(&units("yyyy-MM-dd"), Language::Invariant, false, None);
        prop_assert_eq!(numbers(&text), [date.year, date.month, date.day]);
    }

    #[test]
    fn numeric_times_read_back(time in times()) {
        let text = time.render(&units("HH:mm:ss"), Language::English, false, KEEP);
        prop_assert_eq!(numbers(&text), [time.hour, time.minute, time.second]);
    }

    #[test]
    fn twelve_hours_and_the_marker_give_the_hour(time in times()) {
        let text = time.render(&units("h tt"), Language::English, false, KEEP);
        let hour = numbers(&text);
        prop_assert_eq!(hour.len(), 1);
        let afternoon = text.ends_with(&units("PM"));
        prop_assert_eq!(hour.iter().map(|hour| (hour % 12).saturating_add(if afternoon { 12 } else { 0 })).collect::<Vec<u64>>(), [time.hour]);
    }

    #[test]
    fn omitted_parts_are_not_written(time in times(), minutes: bool, marker: bool) {
        let omit = Omit { minutes, seconds: true, marker };
        let text = time.render(&units("HH:mm:ss tt"), Language::English, false, omit);
        let kept = if minutes { vec![time.hour] } else { vec![time.hour, time.minute] };
        prop_assert_eq!(numbers(&text), kept);
        prop_assert_eq!(text.ends_with(&units("M")), !marker);
    }

    #[test]
    fn quoted_text_is_copied(date in dates(), time in times(), text in "[^']{0,20}") {
        let format = units(&format!("'{text}'"));
        prop_assert_eq!(date.render(&format, Language::Japanese, true, None), units(&text));
        prop_assert_eq!(time.render(&format, Language::Japanese, false, KEEP), units(&text));
    }

    #[test]
    fn other_units_survive_in_order(date in dates(), format in prop::collection::vec(prop_oneof![any::<u16>(), prop::sample::select(units("dMyg' "))], 0..40)) {
        let out = date.render(&format, Language::Japanese, true, Some(0x200E));
        let letters = units("dMyg'");
        let mut left = out.iter();
        for unit in format.iter().filter(|unit| !letters.contains(unit)) {
            prop_assert!(left.any(|written| written == unit));
        }
    }

    #[test]
    fn times_add_nothing_to_a_format_without_letters(time in times(), format in prop::collection::vec(any::<u16>().prop_filter("書式の文字でない", |unit| !units("hHmst'").contains(unit)), 0..40), omit in any::<[bool; 3]>()) {
        let [minutes, seconds, marker] = omit;
        prop_assert_eq!(time.render(&format, Language::English, false, Omit { minutes, seconds, marker }), format);
    }

    #[test]
    fn the_next_day_is_the_next_weekday(date in dates().prop_filter("月の終わりより前", |date| date.day < 28)) {
        let next = Date { day: date.day.saturating_add(1), ..date };
        prop_assert_eq!(next.weekday(), date.weekday().saturating_add(1) % 7);
    }

    #[test]
    fn checked_dates_keep_their_fields(year: u16, month: u16, day: u16) {
        let fields = Date { year: year.into(), month: month.into(), day: day.into() };
        prop_assert!(Date::checked(fields).is_none_or(|date| date == fields));
    }

    #[test]
    fn only_known_calendars_and_kinds_have_texts(japanese: bool, calendar in prop_oneof![0u32..6, any::<u32>()], kind in prop_oneof![0usize..80, any::<usize>()]) {
        let region = if japanese { Region::Japanese } else { Region::English };
        let found = texts(region, calendar, kind);
        prop_assert!(found.is_empty() || ((1..=3).contains(&calendar) && (1..=KINDS).contains(&kind)));
    }

    #[test]
    fn the_formats_of_the_flags_write_the_whole_date_and_time(date in dates(), time in times(), language in prop::sample::select(vec![Language::English, Language::Japanese, Language::Invariant]), style in prop::sample::select(vec![DateStyle::Short, DateStyle::Long, DateStyle::YearMonth]), alternate: bool) {
        let written = date.render(&language.date_format(style, alternate), language, alternate, None);
        prop_assert!(!written.is_empty());
        let written = time.render(&language.time_format(), language, false, KEEP);
        let numbers = numbers(&written);
        prop_assert_eq!(numbers.get(1..).map(<[u64]>::to_vec), Some(vec![time.minute, time.second]));
    }
}

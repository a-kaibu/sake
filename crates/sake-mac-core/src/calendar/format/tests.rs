use proptest::prelude::*;

use super::super::broken_down;
use super::{Zoned, format};

proptest! {
    #[test]
    fn a_date_is_written_as_its_fields(time in 0_i64..200_000_000_000, plain in "[a-z ]{0,6}") {
        let tm = broken_down(time).unwrap();
        let at = Zoned { tm, zone: b"UTC" };
        prop_assert_eq!(format(plain.as_bytes(), at), plain.clone().into_bytes());
        let year = tm.year.wrapping_add(1900);
        let expected = format!("{year:02}-{:02}-{:02} {:02}:{:02}:{:02}", tm.month.wrapping_add(1), tm.day, tm.hour, tm.minute, tm.second);
        prop_assert_eq!(String::from_utf8(format(b"%F %T", at)).unwrap(), expected);
        prop_assert_eq!(String::from_utf8(format(b"%s", at)).unwrap(), time.to_string());
    }
}

use proptest::prelude::*;

use super::super::{Tm, broken_down};
use super::{Zoned, format};

proptest! {
    #[test]
    fn a_date_is_written_as_its_fields(time in 0_i64..200_000_000_000, plain in "[a-z ]{0,6}") {
        let tm = broken_down(time).unwrap();
        let at = Zoned { tm, zone: Some(b"UTC") };
        prop_assert_eq!(format(plain.as_bytes(), at), plain.clone().into_bytes());
        let year = tm.year.wrapping_add(1900);
        let expected = format!("{year:02}-{:02}-{:02} {:02}:{:02}:{:02}", tm.month.wrapping_add(1), tm.day, tm.hour, tm.minute, tm.second);
        prop_assert_eq!(String::from_utf8(format(b"%F %T", at)).unwrap(), expected);
        prop_assert_eq!(String::from_utf8(format(b"%s", at)).unwrap(), time.to_string());
    }

    /// `%Z|%z` は `tm_gmtoff` によらず、名前と夏時間の旗だけで決まる。
    #[test]
    fn a_zone_is_written_by_its_name_and_flag(summer: i32, offset: i64, name in proptest::option::of("[A-Z]{0,5}")) {
        let tm = Tm { summer, offset, ..Tm::default() };
        let written = format(b"%Z|%z", Zoned { tm, zone: name.as_deref().map(str::as_bytes) });
        let unnamed = match summer.signum() {
            -1 => "",
            0 => "UTC",
            _ => "   ",
        };
        let expected = format!("{}|{}", name.as_deref().unwrap_or(unnamed), if summer < 0 { "" } else { "+0000" });
        prop_assert_eq!(String::from_utf8(written).unwrap(), expected);
    }
}

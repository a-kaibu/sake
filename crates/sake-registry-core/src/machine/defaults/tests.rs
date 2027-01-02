use std::fmt::Write;

use proptest::prelude::*;

use super::*;

/// 表の全ての行がキーか値で、値はキーの後にある。
#[test]
fn every_row_is_planted() {
    for width in [Width::Narrow, Width::Wide] {
        let mut keys = 0_u32;
        for text in TABLE.lines() {
            match line(text, width) {
                Some(Line::Key(_)) => keys = keys.saturating_add(1),
                Some(Line::Value(..)) => assert!(keys > 0, "{text}"),
                None => panic!("{text}"),
            }
        }
    }
}

proptest! {
    /// 十六進に書いたバイトは元のバイトに戻り、奇数の桁は断る。
    #[test]
    fn written_bytes_are_read_back(raw in prop::collection::vec(any::<u8>(), 0..20)) {
        let mut digits = String::new();
        for byte in &raw {
            write!(digits, "{byte:02x}").unwrap();
        }
        prop_assert_eq!(bytes(&digits), Some(raw));
        prop_assert_eq!(bytes(&format!("{digits}0")), None);
    }
}

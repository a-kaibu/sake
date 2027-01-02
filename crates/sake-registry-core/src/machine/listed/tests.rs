use proptest::prelude::*;

use super::*;
use crate::tree::folded;

proptest! {
    /// 表の名前はどの大文字と小文字でも見つかり、表を順に調べた答えと同じ。
    #[test]
    fn every_listed_name_is_held(at in any::<prop::sample::Index>(), other in "[a-z.]{1,8}", user: bool) {
        let (list, text) = if user { (Listed::UserClasses, include_str!("../classes_user.txt")) } else { (Listed::MachineClasses, include_str!("../classes_machine.txt")) };
        let lines: Vec<&str> = text.lines().collect();
        let row = lines[at.index(lines.len())].to_ascii_lowercase();
        let units: Vec<u16> = row.encode_utf16().collect();
        prop_assert!(list.holds(&folded(&units)));
        let units: Vec<u16> = other.encode_utf16().collect();
        prop_assert_eq!(list.holds(&folded(&units)), lines.iter().any(|line| line.eq_ignore_ascii_case(&other)));
    }
}

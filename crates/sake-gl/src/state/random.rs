//! 乱数の入力で性質を確かめる。

use proptest::prelude::*;
use sake_geom::Size;

use super::Groups;
use crate::enable::Cap;
use crate::format::Number;

proptest! {
    #[test]
    fn units_swap_back(first in any::<bool>(), second in any::<bool>(), blend in any::<bool>()) {
        let mut groups = Groups::new(Number::new(1).unwrap().format(), Size { width: 4, height: 4 });
        groups.enables.switch(Cap::Texture2d, first);
        groups.other.enables.switch(Cap::Texture2d, second);
        groups.enables.switch(Cap::Blend, blend);
        let before = groups;
        groups.switch_unit();
        prop_assert_eq!([groups.enables.has(Cap::Texture2d), groups.enables.has(Cap::Blend)], [second, blend]);
        groups.switch_unit();
        prop_assert_eq!(groups, before);
    }
}

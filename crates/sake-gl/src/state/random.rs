//! 乱数の入力で性質を確かめる。

use proptest::prelude::*;
use sake_geom::Size;

use super::Groups;
use crate::enable::Cap;
use crate::format::Number;

proptest! {
    #[test]
    fn units_come_back(on in any::<[bool; 8]>(), blend in any::<bool>(), from in 0u32..8, to in 0u32..160) {
        let mut groups = Groups::new(Number::new(1).unwrap().format(), Size { width: 4, height: 4 });
        groups.switch_unit(from);
        for (unit, on) in (0u32..).zip(on) {
            groups.switch_unit(unit);
            groups.enables.switch(Cap::Texture2d, on);
        }
        groups.switch_unit(from);
        groups.enables.switch(Cap::Blend, blend);
        let before = groups;
        groups.switch_unit(to);
        prop_assert_eq!(groups.enables.has(Cap::Blend), blend);
        prop_assert_eq!(groups.enables.has(Cap::Texture2d), usize::try_from(to).ok().and_then(|to| on.get(to)).copied().unwrap_or(false));
        groups.switch_unit(from);
        prop_assert_eq!(groups.enables, before.enables);
        for (unit, on) in (0..).zip(on) {
            prop_assert_eq!(groups.unit(unit).map(|unit| unit.enables.has(Cap::Texture2d)), Some(on));
        }
    }
}

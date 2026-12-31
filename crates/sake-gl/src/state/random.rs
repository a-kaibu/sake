//! 乱数の入力で性質を確かめる。

use proptest::prelude::*;
use sake_num::{Absent, OrAbsent as _};
use sake_geom::Size;

use super::{FIRST_COORDS, Groups, UNITS, coordinate_unit, unit_coords};
use crate::enable::{Cap, Enables};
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
        prop_assert_eq!(groups.enables.has(Cap::Texture2d), usize::try_from(to).ok().and_then(|to| on.get(to)).copied().absent(Absent::PastEnd, false));
        groups.switch_unit(from);
        prop_assert_eq!(groups.enables, before.enables);
        for (unit, on) in (0..).zip(on) {
            prop_assert_eq!(groups.unit(unit).map(|unit| unit.enables.has(Cap::Texture2d)), Some(on));
        }
    }

    #[test]
    fn coords_are_read_by_unit(word in 0x84b0u32..0x84e0, value in -4.0f32..4.0) {
        let mut all = [FIRST_COORDS; UNITS];
        let unit = coordinate_unit(word);
        prop_assert_eq!(unit.is_some(), (0x84c0..0x84c8).contains(&word));
        if let Some(slot) = unit.and_then(|unit| all.get_mut(unit)) {
            *slot = [value; 4];
        }
        for at in 0..=UNITS {
            prop_assert_eq!(unit_coords(&all, at), if unit == Some(at) { [value; 4] } else { FIRST_COORDS });
        }
    }

    #[test]
    fn unit_switches_move_their_own_alone(on in any::<bool>(), blend in any::<bool>()) {
        let mut enables = Enables::default();
        enables.switch(Cap::Texture2d, on);
        enables.switch(Cap::Blend, blend);
        let own = enables.per_unit();
        prop_assert_eq!([own.has(Cap::Texture2d), own.has(Cap::Blend), own.has(Cap::Dither)], [on, false, false]);
        let mut other = Enables::default();
        other.take_unit(own);
        prop_assert_eq!([other.has(Cap::Texture2d), other.has(Cap::Blend), other.has(Cap::Dither)], [on, false, true]);
    }
}

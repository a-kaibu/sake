use proptest::prelude::*;

use super::{Place, every, searched};
use crate::host::Object;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_the_table_answers_by_place(number in prop_oneof![0..8_u32, any::<u32>()], tag in prop_oneof![0..0x40_u32, any::<u32>()]) {
        let all = every();
        let place = Place(number);
        let found = all.iter().find(|(known, _)| *known == place);
        prop_assert_eq!(place.driver().is_some(), found.is_some());
        prop_assert_eq!(Object::Driver.handle(number).and_then(Place::listed), found.map(|_| place));
        prop_assert_eq!(place.priority(), number.saturating_add(1));
        prop_assert_eq!(usize::try_from(Place::count()), Ok(all.len()));
        let sizes: Vec<u32> = all.iter().flat_map(|(_, driver)| driver.tags).filter(|([known, ..], _)| *known == tag).map(|([_, size, ..], _)| *size).collect();
        prop_assert_eq!(Place::largest(Some(tag)), sizes.iter().copied().max());
        prop_assert_eq!(Place::handled(tag), !sizes.is_empty());
        for (_, driver) in &all {
            let handles = u16::try_from(tag).is_ok_and(|tag| driver.handles(tag));
            prop_assert_eq!(handles, u16::try_from(tag).is_ok() && driver.size(Some(tag)).is_some());
            prop_assert_eq!(driver.is_codec(), driver.support() % 2 == 1);
            prop_assert_eq!(Some(driver.largest()), driver.size(None));
        }
        let (converters, codecs): (Vec<_>, Vec<_>) = all.iter().copied().partition(|(_, driver)| !driver.is_codec());
        let order: Vec<Place> = converters.iter().chain(&codecs).map(|(place, _)| *place).collect();
        prop_assert_eq!(searched().iter().map(|(place, _)| *place).collect::<Vec<_>>(), order);
    }
}

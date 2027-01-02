//! 鎖に尋ねる方法の性質の試験。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;

use super::super::testing::{OUT, THIS, a_chain_on, memory, words};
use super::*;

fn machine<'a>(objects: &'a Objects<Kind>, memory: &'a mut BTreeMap<u32, u8>) -> Machine<'a> {
    Machine { objects, guest: Guest::sole(memory), screen: [0; 4], sizes: &[], refresh: 0, primary: 0, shared: 0 }
}

proptest! {
    #[test]
    fn a_chain_tells_its_words(presents in any::<u32>()) {
        let objects = a_chain_on(0, 1, presents);
        let args = (ComObject(THIS), Va::new(OUT));
        let told = |method: fn(Machine<'_>, (ComObject, Va)) -> Result<Answer, Halt>| {
            let mut bytes = memory(0);
            method(machine(&objects, &mut bytes), args).map(|_| words(&bytes))
        };
        prop_assert_eq!(told(chain_desc).map(|w| w.len()), Ok(15));
        prop_assert_eq!(told(chain_desc1).map(|w| w.len()), Ok(12));
        prop_assert_eq!(told(chain_full_desc), Ok(vec![60, 1, 0, 0, 1]));
        prop_assert_eq!(told(chain_window), Ok(vec![5]));
        prop_assert_eq!(told(get_last_present_count), Ok(vec![presents]));
    }

    #[test]
    fn only_a_screen_has_an_output(index in 0usize..2) {
        let objects = a_chain_on(index, 1, 0);
        let mut bytes = memory(0);
        let args = (ComObject(THIS), Va::new(OUT));
        let step = GetContainingOutput::start(machine(&objects, &mut bytes), args);
        prop_assert_eq!(matches!(step, Ok(Step::Ask(..))), index == 0);
        let statistics = get_frame_statistics(machine(&objects, &mut bytes), args);
        prop_assert_eq!(statistics.is_err(), index == 0);
    }
}

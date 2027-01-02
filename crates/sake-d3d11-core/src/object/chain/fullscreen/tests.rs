//! 全画面の切り替えの性質の試験。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Bool32, ComObject};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};

use super::*;
use crate::object::testing::{OUT, THIS, a_chain_on, memory, words};

fn watching<'a>(objects: &'a mut Objects<Kind>, memory: &'a mut BTreeMap<u32, u8>) -> Watching<'a> {
    Watching { objects, guest: Guest::sole(memory) }
}

proptest! {
    #[test]
    fn only_a_chain_without_an_output_falls_back(windowed in 0u32..3, output in any::<bool>()) {
        let (full, status) = windowing([60, 1, 0, 0, windowed], output);
        prop_assert_eq!(full[4], u32::from(windowed != 0 || !output));
        prop_assert_eq!(status, if windowed == 0 && !output { OCCLUDED } else { 0 });
        let mut objects = a_chain_on(0, full[4], 0);
        let mut bytes = memory(0);
        let (_, chain) = chain_of(watching(&mut objects, &mut bytes).objects, ComObject(THIS)).expect("鎖");
        prop_assert_eq!(is_full(chain), windowed == 0 && output);
    }

    #[test]
    fn only_a_chain_with_a_screen_switches(index in 0usize..2, full in 0u32..2) {
        let mut objects = a_chain_on(index, 1, 0);
        let mut bytes = memory(0);
        let args = (ComObject(THIS), Bool32(full), ComObject(0));
        let step = SetFullscreenState::start(watching(&mut objects, &mut bytes), args);
        let asks = matches!(step, Ok(Step::Ask(Screen::Shape(_), Switching::Shaped(..))));
        prop_assert_eq!(asks, index == 0 && full == 1);
        if index == 1 {
            let told = if full == 1 { UNSUPPORTED } else { 0 };
            prop_assert!(matches!(step, Ok(Step::Done(answer)) if answer == Answer::new(told)));
        }
        let args = (ComObject(THIS), Va::new(OUT), Va::new(0));
        let machine = Machine { objects: &objects, guest: Guest::sole(&mut bytes), screen: [0; 4], sizes: &[], refresh: 0, primary: 0, shared: 0 };
        prop_assert!(matches!(GetFullscreenState::start(machine, args), Ok(Step::Done(_))));
        prop_assert_eq!(words(&bytes).first().copied(), Some(0));
    }
}

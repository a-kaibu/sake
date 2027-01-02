//! 鎖に尋ねる方法の性質の試験。

use crate::object::chain::pacing::Queue;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Guest;

use super::super::testing::{OUT, THIS, a_device, memory, words};
use super::*;

/// 装置の面の鎖と、そのアダプタ `index`。
fn a_chain(index: usize, presents: u32) -> Objects<Kind> {
    let mut objects = Objects::default();
    let adapter = objects.place(Kind::Adapter { index }, Vec::new(), Vec::new()).expect("アダプタ");
    let device = objects.place(a_device(), vec![adapter], Vec::new()).expect("装置");
    let chain = Chain { window: Hwnd(5), desc: [640, 480, 28, 0, 1, 0, 32, 2, 0, 3, 0, 9], full: [60, 1, 0, 0, 1], presents, queued: Queue::default() };
    let chain = objects.place(Kind::SwapChain(Box::new(chain)), vec![device], Vec::new()).expect("鎖");
    objects.show(chain, Face::Main, THIS).expect("面");
    objects
}

fn machine<'a>(objects: &'a Objects<Kind>, memory: &'a mut BTreeMap<u32, u8>) -> Machine<'a> {
    Machine { objects, guest: Guest::sole(memory), screen: [0; 4], sizes: &[], refresh: 0, primary: 0, shared: 0 }
}

proptest! {
    #[test]
    fn a_chain_tells_its_words(presents in any::<u32>()) {
        let objects = a_chain(0, presents);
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
    fn a_chain_stays_windowed(full in 0u32..2, output in 0u32..2) {
        let objects = a_chain(0, 0);
        let mut bytes = memory(0);
        let answer = set_fullscreen_state(machine(&objects, &mut bytes), (ComObject(THIS), Bool32(full), ComObject(output)));
        prop_assert_eq!(answer.is_ok(), full == 0 && output == 0);
        let answer = get_fullscreen_state(machine(&objects, &mut bytes), (ComObject(THIS), Va::new(OUT), Va::new(OUT.saturating_add(4))));
        prop_assert_eq!(answer, Ok(Answer::new(0)));
        prop_assert_eq!(words(&bytes), vec![0, 0]);
    }

    #[test]
    fn only_a_screen_has_an_output(index in 0usize..2) {
        let objects = a_chain(index, 0);
        let mut bytes = memory(0);
        let args = (ComObject(THIS), Va::new(OUT));
        let step = GetContainingOutput::start(machine(&objects, &mut bytes), args);
        prop_assert_eq!(matches!(step, Ok(Step::Ask(..))), index == 0);
        let statistics = get_frame_statistics(machine(&objects, &mut bytes), args);
        prop_assert_eq!(statistics.is_err(), index == 0);
    }

    #[test]
    fn only_a_chain_without_an_output_falls_back(numerator in any::<u32>(), windowed in 0u32..3, output in any::<bool>()) {
        let full = [numerator, 1, 0, 0, windowed];
        let made = windowing(full, output);
        prop_assert_eq!(made.is_err(), windowed == 0 && output);
        if let Ok((kept, status)) = made {
            prop_assert_eq!(kept, [numerator, 1, 0, 0, 1]);
            prop_assert_eq!(status, if windowed == 0 { OCCLUDED } else { 0 });
        }
    }

    #[test]
    fn a_chain_without_an_output_cannot_fill_a_screen(full in 1u32..3) {
        let objects = a_chain(1, 0);
        let mut bytes = memory(0);
        let answer = set_fullscreen_state(machine(&objects, &mut bytes), (ComObject(THIS), Bool32(full), ComObject(0)));
        prop_assert_eq!(answer, Ok(Answer::new(0x887A_0004)));
    }
}

//! 全画面の切り替えの性質の試験。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Bool32, ComObject, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};

use super::*;
use crate::object::chain::pacing::Queue;
use crate::object::testing::{OUT, THIS, a_device, memory, words};

/// アダプタ `index` の装置の鎖。`windowed` は全画面の説明の Windowed。
fn a_chain(index: usize, windowed: u32) -> Objects<Kind> {
    let mut objects = Objects::default();
    let adapter = objects.place(Kind::Adapter { index }, Vec::new(), Vec::new()).expect("アダプタ");
    let device = objects.place(a_device(), vec![adapter], Vec::new()).expect("装置");
    let chain = Chain { window: Hwnd(5), desc: [640, 480, 28, 0, 1, 0, 32, 2, 0, 3, 0, 9], full: [60, 1, 0, 0, windowed], presents: 0, queued: Queue::default(), restore: None };
    let chain = objects.place(Kind::SwapChain(Box::new(chain)), vec![device], Vec::new()).expect("鎖");
    objects.show(chain, Face::Main, THIS).expect("面");
    objects
}

fn watching<'a>(objects: &'a mut Objects<Kind>, memory: &'a mut BTreeMap<u32, u8>) -> Watching<'a> {
    Watching { objects, guest: Guest::sole(memory) }
}

proptest! {
    #[test]
    fn only_a_chain_without_an_output_falls_back(windowed in 0u32..3, output in any::<bool>()) {
        let (full, status) = windowing([60, 1, 0, 0, windowed], output);
        prop_assert_eq!(full[4], u32::from(windowed != 0 || !output));
        prop_assert_eq!(status, if windowed == 0 && !output { OCCLUDED } else { 0 });
        let mut objects = a_chain(0, full[4]);
        let mut bytes = memory(0);
        let (_, chain) = chain_of(watching(&mut objects, &mut bytes).objects, ComObject(THIS)).expect("鎖");
        prop_assert_eq!(is_full(chain), windowed == 0 && output);
    }

    #[test]
    fn only_a_chain_with_a_screen_switches(index in 0usize..2, full in 0u32..2) {
        let mut objects = a_chain(index, 1);
        let mut bytes = memory(0);
        let args = (ComObject(THIS), Bool32(full), ComObject(0));
        let step = SetFullscreenState::start(watching(&mut objects, &mut bytes), args);
        let asks = matches!(step, Ok(Step::Ask(Screen::Shape(_), Switching::Shaped(..))));
        prop_assert_eq!(asks, index == 0 && full == 1);
        if index == 1 {
            prop_assert_eq!(step, Ok(Step::Done(Answer::new(if full == 1 { UNSUPPORTED } else { 0 }))));
        }
        let args = (ComObject(THIS), Va::new(OUT), Va::new(0));
        let machine = Machine { objects: &objects, guest: Guest::sole(&mut bytes), screen: [0; 4], sizes: &[], refresh: 0, primary: 0, shared: 0 };
        prop_assert!(matches!(GetFullscreenState::start(machine, args), Ok(Step::Done(_))));
        prop_assert_eq!(words(&bytes).first().copied(), Some(0));
    }
}

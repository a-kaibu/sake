use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::tests::{put, shaper, words};

fn memory() -> BTreeMap<u32, u8> {
    (0x100..0x120).map(|at| (at, 0xFF)).collect()
}

#[test]
fn a_factory_asks_for_its_device() {
    let mut memory = memory();
    let out = Va::new(0x100);
    let step = CreateDevice::start(shaper(&mut memory), (ComObject(1), ComObject(9), out));
    assert_eq!(step, Ok(Step::Ask(MakingDevice { factory: Some(1), dxgi: 9 }, Placed { out: 0x100 })));
    for (address, code) in [(0x2000, S_OK), (0, E_INVALIDARG)] {
        let done = CreateDevice::resume(shaper(&mut memory), Placed { out: 0x100 }, address);
        assert_eq!(done, Ok(Step::Done(Answer::new(code))));
        assert_eq!(words(&mut memory, 0x100, 1), [address]);
    }
    assert!(CreateDevice::start(shaper(&mut memory), (ComObject(2), ComObject(9), out)).is_err());
}

#[test]
fn unknown_properties_make_nothing() {
    let mut memory = memory();
    put(&mut memory, 0x110, &[2, 0, 0]);
    let args = (ComObject(9), Va::new(0x110), Va::new(0x100));
    assert_eq!(CreateDeviceAlone::start(shaper(&mut memory), args), Ok(Step::Done(Answer::new(E_INVALIDARG))));
    assert_eq!(words(&mut memory, 0x100, 1), [0]);
    put(&mut memory, 0x110, &[1, 3, 0]);
    let step = CreateDeviceAlone::start(shaper(&mut memory), args);
    assert_eq!(step, Ok(Step::Ask(MakingDevice { factory: None, dxgi: 9 }, Placed { out: 0x100 })));
    let done = CreateDeviceAlone::resume(shaper(&mut memory), Placed { out: 0x100 }, 0x2000);
    assert_eq!(done, Ok(Step::Done(Answer::new(S_OK))));
}

proptest! {
    #[test]
    fn options_do_not_matter(threading in 0..4u32, level in 0..6u32, one in any::<u32>(), other in any::<u32>()) {
        let [first, second] = [one, other].map(|options| known_device([threading, level, options].into()));
        prop_assert_eq!(first, second);
        prop_assert_eq!(first, threading < 2 && level < 4);
    }
}

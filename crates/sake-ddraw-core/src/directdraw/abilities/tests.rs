use proptest::prelude::*;
use sake_winapi::args::{DataLength, Flags, Millis};
use sake_winapi::guest::Va;

use super::*;
use crate::borrow::bench::{DATA, OUT, THIS, memory, poke, run, table};
use crate::faces::{DrawVersion, Maker};
use crate::held::Device;
use crate::objects::Kind;

proptest! {
    #[test]
    fn ddraw_caps_and_mode_tests_follow_their_arguments(size in prop_oneof![Just(0x13c_u32), Just(0x16c), Just(0x17c), 0_u32..8], exclusive: bool) {
        let mut device = Device::new(DrawVersion::Seventh, Maker::Ex);
        device.exclusive = exclusive;
        let mut held = table(Kind::Device(Box::new(device)));
        let mut memory = memory();
        poke(&mut memory, DATA, &size.to_le_bytes());
        let caps = run(&mut held, &mut memory, |s| get_caps(s, (THIS, DATA, Va::new(0))));
        let known = matches!(size, 0x13c | 0x16c | 0x17c);
        match caps {
            Ok(answer) => prop_assert_eq!(answer.value, if known { DD_OK } else { E_INVALIDARG }),
            // 0x17c の構造は試験のメモリの終わりを越える。
            Err(_) => prop_assert!(known),
        }
        prop_assert_eq!(run(&mut held, &mut memory, |s| get_caps(s, (THIS, Va::new(0), Va::new(0)))).unwrap().value, E_INVALIDARG);
        let evaluated = run(&mut held, &mut memory, |s| evaluate_mode(s, (THIS, Flags(0), Millis(size))));
        let tested = run(&mut held, &mut memory, |s| start_mode_test(s, (THIS, OUT, DataLength(size), Flags(0))));
        prop_assert_eq!((evaluated.is_err(), tested.is_err()), (exclusive, exclusive));
    }
}

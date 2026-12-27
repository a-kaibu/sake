use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::testing::{bytes, word};
use crate::cases::WindowscodecsCase;

/// 据え付けの物と出力先。
const THIS: ComObject = ComObject(0x1000);
const OUT: u32 = 0x4000;

const HELD: Held = Held { size: (3, 2), stride: 12, bytes: 24, at: 0x8000, format: [9; 16] };

struct One;

impl Holds for One {
    fn held(&self, at: u32) -> Option<Held> {
        (at == THIS.0).then_some(HELD)
    }
}

struct World(BTreeMap<u32, u8>);

impl World {
    fn new() -> Self {
        let mut memory = BTreeMap::new();
        for at in OUT..OUT + 0x100 {
            memory.insert(at, 0xcc);
        }
        Self(memory)
    }

    fn call(&mut self, call: impl FnOnce(State<'_>) -> Result<Answer, Halt>) -> Result<u32, Halt> {
        let guest = Guest::new(&mut self.0, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
        call(State { locks: &One, guest }).map(|answer| answer.value)
    }

}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 据え付けの値を書く。出力先の一つでも NULL なら E_INVALIDARG で何も書かない。
    #[test]
    fn the_lock_is_told(first in any::<bool>(), second in any::<bool>()) {
        let a = Va::new(if first { OUT } else { 0 });
        let b = Va::new(if second { OUT.wrapping_add(8) } else { 0 });
        let both = first && second;
        let mut world = World::new();
        let answered = world.call(|state| get_size(state, (THIS, a, b))).unwrap();
        prop_assert_eq!(answered, if both { 0 } else { 0x8007_0057 });
        let kept = if both { (3, 2) } else { (0xcccc_cccc, 0xcccc_cccc) };
        prop_assert_eq!((word(&world.0, OUT), word(&world.0, OUT.wrapping_add(8))), kept);
        let mut world = World::new();
        world.call(|state| get_data_pointer(state, (THIS, a, b))).unwrap();
        let kept = if both { (24, 0x8000) } else { (0xcccc_cccc, 0xcccc_cccc) };
        prop_assert_eq!((word(&world.0, OUT), word(&world.0, OUT.wrapping_add(8))), kept);
        let mut world = World::new();
        world.call(|state| get_stride(state, (THIS, a))).unwrap();
        prop_assert_eq!(word(&world.0, OUT), if first { 12 } else { 0xcccc_cccc });
        world.call(|state| get_pixel_format(state, (THIS, a))).unwrap();
        let guid = if first { 9 } else { 0xcc };
        prop_assert_eq!(bytes(&world.0, OUT, 16), vec![guid; 16]);
        let stopped = Err(Halt::Refused(WindowscodecsCase::NotWicObject.into()));
        prop_assert_eq!(world.call(|state| get_stride(state, (ComObject(0x9000), a))), stopped);
    }
}

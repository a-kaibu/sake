use sake_geom::Size;
use proptest::prelude::*;
use sake_winapi::args::Flags;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::*;
use crate::testing::{guest_of, memory_at};

const AT: u32 = 0x100;

fn view(memory: &mut sake_ordered::BTreeMap<u32, u8>) -> View<'_> {
    View { now: Size { width: 800, height: 600 }, home: Size { width: 1024, height: 768 }, guest: guest_of(memory) }
}

proptest! {
    #[test]
    fn a_buffer_size_is_written_or_refused(flags in prop_oneof![0_u32..0x38, Just(0x8000_0000)]) {
        let mut memory = memory_at(AT, &[9, 9]);
        let args = (Flags(flags), Va::new(AT), Va::new(AT.wrapping_add(4)));
        let answer = get_display_config_buffer_sizes(view(&mut memory), args);
        match read_flags(flags) {
            Read::Asked(_) => prop_assert_eq!(answer, Ok(Answer::new(0))),
            Read::Invalid => prop_assert_eq!(answer, Ok(Answer::new(INVALID))),
            Read::Unmeasured => prop_assert!(answer.is_err()),
        }
    }

    #[test]
    fn a_query_fills_or_refuses(paths in 0_u32..3, capacity in 0_u32..4) {
        let mut memory = memory_at(AT, &[paths, capacity]);
        memory.extend((0x200_u32..0x600).map(|at| (at, 0xAA)));
        let args = (Flags(2), Va::new(AT), Va::new(0x200), Va::new(AT.wrapping_add(4)), Va::new(0x400), Va::new(0));
        let answer = query_display_config(view(&mut memory), args);
        let expected = if paths == 0 { INVALID } else if capacity < 2 { INSUFFICIENT } else { 0 };
        prop_assert_eq!(answer, Ok(Answer::new(expected)));
        let written = memory.range(0x400..0x500).filter(|&(_, &byte)| byte != 0xAA).count();
        let room = if paths == 0 { 0 } else { capacity.min(2) };
        let changed: [u32; 3] = [0, 64, 100];
        let expected_bytes = changed.get(sake_num::host_len(room)).copied().unwrap_or(0);
        prop_assert!(written <= sake_num::host_len(expected_bytes));
    }

    #[test]
    fn a_stranger_is_refused_as_measured(id in 0_u32..3, long in any::<bool>()) {
        let [low, high] = luid_words();
        let size = if long { 100 } else { 84 };
        let mut memory = memory_at(AT, &[1, size, low, high, id]);
        let answer = display_config_get_device_info(view(&mut memory), (Va::new(AT),));
        let expected = if long { INVALID } else if id != 0 { 31 } else { 0 };
        prop_assert_eq!(answer, Ok(Answer::new(expected)));
    }
}

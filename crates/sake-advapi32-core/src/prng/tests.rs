use proptest::prelude::*;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::guest::{Ptr, Va};
use sake_winapi::portable::SizeT;
use sake_winapi::step::{Answer, Halt};

use super::{Handed, Prng, process_prng};
use crate::random::Stream;

proptest! {
    /// 呼び出しは前の続きの塊を書く。大きさ 0 と書けない入れ物は並びを進めない。
    #[test]
    fn each_call_continues_the_stream(lengths in prop::collection::vec(0u32..100, 1..6)) {
        let mut heap = SoleHeap::new();
        let mut handed = Handed::default();
        let mut used = 0;
        for length in lengths {
            let far = if length == 0 { Ok(Answer::new(1)) } else { Err(()) };
            for at in [0, 0xFFFF_0000, u64::MAX] {
                let done = process_prng(Prng { guest: heap.guest(), handed: &mut handed }, (Ptr::new(at), SizeT(u64::from(length))));
                prop_assert_eq!(done.map_err(|halt| assert!(matches!(halt, Halt::Refused(_)))), far);
            }
            let expected = Stream::Primitives.draw(used, usize::try_from(length).unwrap());
            let done = process_prng(Prng { guest: heap.guest(), handed: &mut handed }, (Ptr::new(0x100), SizeT(u64::from(length))));
            prop_assert_eq!(done, Ok(Answer::new(1)));
            prop_assert_eq!(heap.guest().read_vec(Va::new(0x100), usize::try_from(length).unwrap()).unwrap(), expected.bytes);
            used = expected.used;
        }
    }
}

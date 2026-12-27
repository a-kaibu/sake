use core::num::NonZeroU32;

use kome::{InstanceId, ObjectId};
use proptest::prelude::*;

use super::Signals;

proptest! {
    /// どの形でも、並びは作ったときの合図の順。
    #[test]
    fn the_slice_is_what_was_listed(slots in prop::collection::vec(any::<u32>(), 0..5)) {
        let listed: Vec<ObjectId> = slots.iter().map(|slot| ObjectId::saved(*slot, NonZeroU32::MIN, InstanceId::new(1))).collect();
        let signals = match listed.as_slice() {
            [] => Signals::None,
            [one] => Signals::One(*one),
            many => Signals::Many(many.to_vec()),
        };
        prop_assert_eq!(signals.as_slice(), listed.as_slice());
        prop_assert_eq!(sake_save::read(&sake_save::write(&signals)), Ok(signals));
    }
}

use proptest::prelude::*;

use super::*;

fn thread_of(number: u32) -> ThreadId {
    ThreadId::saved(number, core::num::NonZeroU32::MIN, kome::InstanceId::new(1))
}

proptest! {
    #[test]
    fn each_thread_keeps_its_own_switch(steps in prop::collection::vec((1u32..5, any::<bool>(), any::<bool>()), 0..24)) {
        let mut switches = Switches::default();
        let mut model = std::collections::BTreeMap::new();
        for (number, on, ends) in steps {
            let thread = thread_of(number);
            if ends {
                switches.exited(thread);
                model.remove(&number);
            } else {
                switches.set(thread, on);
                model.insert(number, on);
            }
            for other in 1u32..5 {
                prop_assert_eq!(switches.is_on(thread_of(other)), model.get(&other).copied().unwrap_or(true));
            }
        }
    }
}

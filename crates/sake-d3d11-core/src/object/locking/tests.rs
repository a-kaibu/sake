//! スレッドを待たせる錠の性質の試験。

use kome::InstanceId;
use proptest::prelude::*;
use sake_winapi::args::{ComObject, Millis};
use sake_winapi::portable::LargeInteger;
use sake_winapi::step::{Answer, Operation, Step};

use super::*;
use crate::object::testing::{THIS, a_buffer, a_device, contexts, table};
use crate::resource::MISC_KEYED;

/// 資源の面。
const RESOURCE: u32 = 0x1100;

/// 錠の方法の状態の持ち主。
struct World {
    objects: Objects<Kind>,
    discarded: Option<Id>,
    mutexes: BTreeMap<Id, Mutex<Id, ThreadId>>,
    acquiring: BTreeMap<ThreadId, Acquiring>,
    entering: BTreeMap<ThreadId, Entering>,
}

impl World {
    fn new(mut objects: Objects<Kind>) -> Self {
        a_buffer(&mut objects, RESOURCE, MISC_KEYED);
        World { objects, discarded: None, mutexes: BTreeMap::new(), acquiring: BTreeMap::new(), entering: BTreeMap::new() }
    }

    fn locking(&mut self, thread: u32) -> Locking<'_> {
        Locking { objects: &mut self.objects, discarded: &mut self.discarded, mutexes: &mut self.mutexes, acquiring: &mut self.acquiring, entering: &mut self.entering, thread: ThreadId::saved(thread, core::num::NonZeroU32::MIN, InstanceId::new(1)) }
    }
}

proptest! {
    #[test]
    fn a_free_lock_is_taken_once(key in any::<u64>()) {
        let mut world = World::new(contexts(None).0);
        let held = |step: &Result<Step<Hold, Keyed>, Halt>, value: u32| matches!(step, Ok(Step::Done(answer)) if *answer == Answer::new(value));
        let taken = AcquireSync::start(world.locking(1), (ComObject(RESOURCE), LargeInteger(0), Millis(0)));
        prop_assert!(held(&taken, 0));
        let again = AcquireSync::start(world.locking(1), (ComObject(RESOURCE), LargeInteger(0), Millis(0)));
        prop_assert!(held(&again, 0x887A_0001));
        let released = ReleaseSync::start(world.locking(1), (ComObject(RESOURCE), LargeInteger(key)));
        prop_assert!(held(&released, 0));
        let other = AcquireSync::start(world.locking(1), (ComObject(RESOURCE), LargeInteger(key.wrapping_add(1)), Millis(0)));
        prop_assert!(held(&other, 0x102));
        let back = AcquireSync::start(world.locking(1), (ComObject(RESOURCE), LargeInteger(key), Millis(0)));
        prop_assert!(held(&back, 0));
    }

    #[test]
    fn a_second_thread_waits_for_the_gate(first in 1u32..100) {
        let second = first.saturating_add(1);
        let mut world = World::new(table(a_device()));
        let entered = Enter::start(world.locking(first), (ComObject(THIS),));
        prop_assert!(matches!(entered, Ok(Step::Done(_))));
        let queued = Enter::start(world.locking(second), (ComObject(THIS),));
        prop_assert!(matches!(queued, Ok(Step::Ask(Hold::Create, _))));
        let refused = Leave::start(world.locking(second), (ComObject(THIS),));
        prop_assert!(refused.is_err());
    }
}

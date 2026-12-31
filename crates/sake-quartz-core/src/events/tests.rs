use core::num::NonZeroU32;

use kome::{Duration, InstanceId, Instant, ObjectId, TimerId};
use proptest::prelude::*;
use sake_winapi::args::ComObject;

use super::{Effect, completes, drain_to_completion, left_stop, poll_completion, reflect, reschedule, sync, take_notice};
use crate::controls::tests::World;
use crate::graph::Lamp;
use crate::notices::{EC_CLOCK_CHANGED, EC_PAUSED};

const THIS: ComObject = ComObject(0x100);

proptest! {
    /// 終わりの知らせは一度だけ列に入り、イベントは列の様子に従う。
    #[test]
    fn the_end_is_told_once(length in 1_u64..100, later in 0_u64..200, wait: bool) {
        let mut world = World::new(true);
        let graph = world.graphs.kind_mut(THIS.0).unwrap();
        let lamp = Lamp { object: ObjectId::saved(1, NonZeroU32::MIN, InstanceId::new(1)), timer: TimerId::saved(2, NonZeroU32::MIN, InstanceId::new(1)) };
        graph.lamp = Some(lamp);
        graph.song.as_mut().unwrap().1 = crate::playback::Playback::new(Duration::from_nanos(length));
        graph.song.as_mut().unwrap().1.run(Instant::from_nanos(0));
        let mut effects = Vec::new();
        let mut view = world.view();
        left_stop(&mut view, THIS, &mut effects).unwrap();
        prop_assert_eq!(take_notice(&mut view, THIS, &mut effects).unwrap(), Some(EC_CLOCK_CHANGED));
        prop_assert_eq!(take_notice(&mut view, THIS, &mut effects).unwrap(), Some(EC_PAUSED));
        prop_assert_eq!(take_notice(&mut view, THIS, &mut effects).unwrap(), None);
        view.now = Instant::from_nanos(later);
        let ended = later >= length;
        sync(&mut view, THIS, &mut effects).unwrap();
        sync(&mut view, THIS, &mut effects).unwrap();
        prop_assert_eq!(completes(&mut view, THIS).unwrap(), ended);
        effects.clear();
        reschedule(&mut view, THIS, &mut effects).unwrap();
        let due = (!ended).then(|| Instant::from_nanos(length));
        prop_assert_eq!(&effects, &vec![Effect::Lamp { lamp, waiting: ended, due }]);
        let found = if wait { drain_to_completion(&mut view, THIS, &mut effects) } else { poll_completion(&mut view, THIS, &mut effects) };
        prop_assert_eq!(found.unwrap(), ended);
        prop_assert!(!completes(&mut view, THIS).unwrap());
        effects.clear();
        reflect(&mut view, THIS, &mut effects).unwrap();
        let lowered = matches!(effects.as_slice(), [Effect::Lamp { waiting: false, .. }]);
        prop_assert!(lowered);
    }
}

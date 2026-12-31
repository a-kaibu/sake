use core::num::NonZeroU32;

use kome::{InstanceId, ObjectId, ThreadId, TimerId};
use proptest::prelude::*;
use sake_host::SoundStream;
use sake_winapi::args::{ComObject, Handle, Number};
use sake_winapi::step::{Operation, Step};

use super::{Made, Make, MusicGraph, MusicGraphOn, SetNotifyWindow, Then};
use crate::controls::View;
use crate::controls::tests::World;
use crate::events::Effect;
use crate::graph::{Lamp, Window};

const THIS: ComObject = ComObject(0x100);

/// 頼みに `answer` で答え続け、頼まれたことと答え (戻り値と、最後のエラーを 0 にするか) を返す。
fn driven<O>(world: &mut World, args: O::Args, answer: impl Fn(&Make) -> Made) -> (Vec<Make>, (u32, bool))
where
    O: for<'a> Operation<State<'a> = View<'a>, Ask = Make, Next = Then>,
{
    let mut step = O::start(world.view(), args).unwrap();
    let mut asked = Vec::new();
    loop {
        match step {
            Step::Done(done) => return (asked, (done.value, done.error.is_some())),
            Step::Ask(make, then) => {
                let reply = answer(&make);
                asked.push(make);
                step = O::resume(world.view(), then, reply).unwrap();
            }
        }
    }
}

/// 頼みごとの、決まった答え。
fn answered(make: &Make) -> Made {
    let instance = InstanceId::new(1);
    match make {
        Make::Graph => Made::Address(0x300),
        Make::Attach(_) => Made::Lamp(Lamp { object: ObjectId::saved(1, NonZeroU32::MIN, instance), timer: TimerId::saved(2, NonZeroU32::MIN, instance) }),
        Make::Notifier => Made::Notifier(ThreadId::saved(3, NonZeroU32::MIN, instance), ObjectId::saved(4, NonZeroU32::MIN, instance)),
        Make::Do(_) => Made::Nothing,
    }
}

proptest! {
    #[test]
    fn a_new_graph_is_kept(noticed: u32) {
        let mut world = World::new(false);
        let (asked, done) = driven::<MusicGraph>(&mut world, (), answered);
        prop_assert_eq!((asked, done), (vec![Make::Graph], (0x300, false)));
        prop_assert!(world.graphs.kind(0x300).unwrap().lamp.is_none());
        let (asked, done) = driven::<MusicGraphOn>(&mut world, (Handle(noticed),), answered);
        prop_assert_eq!((asked, done), (vec![Make::Graph, Make::Attach(Handle(noticed))], (0x300, false)));
        prop_assert!(world.graphs.kind(0x300).unwrap().lamp.is_some());
    }

    #[test]
    fn the_window_is_told_of_queued_notices(queued: bool, hwnd in 0_u32..3) {
        let mut world = World::new(true);
        if queued {
            world.notices.entry(SoundStream(1)).or_default().push(1);
        }
        let args = (THIS, Number(hwnd), Number(7), Number(8));
        let (asked, done) = driven::<SetNotifyWindow>(&mut world, args, answered);
        let window = Window { hwnd, message: 7, data: 8 };
        let posts: Vec<Make> = if queued { vec![Make::Do(Effect::Post(window))] } else { vec![] };
        if hwnd == 0 {
            prop_assert_eq!((asked, done), (vec![], (0, false)));
            prop_assert!(world.graphs.kind(THIS.0).unwrap().window.is_none());
        } else {
            prop_assert_eq!(asked.first(), Some(&Make::Notifier));
            prop_assert_eq!(asked.iter().filter(|make| matches!(make, Make::Do(Effect::Post(_)))).count(), posts.len());
            prop_assert_eq!(done, (0, queued));
            prop_assert_eq!(world.services.len(), 1);
            let (again, done) = driven::<SetNotifyWindow>(&mut world, args, answered);
            prop_assert!(!again.contains(&Make::Notifier));
            prop_assert_eq!(done, (0, queued));
        }
    }
}

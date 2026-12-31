use kome::Instant;
use proptest::prelude::*;
use sake_winapi::args::ComObject;
use sake_winapi::step::{Halt, Operation, Step};

use super::{Pausing, Running, S_FALSE, Stopping, Todo, Transport};
use crate::cases::QuartzCase;
use crate::controls::View;
use crate::controls::tests::World;
use crate::events::Effect;

const THIS: ComObject = ComObject(0x100);

/// 頼みを全て果たし、頼まれたことと答え (戻り値と、最後のエラーを 0 にするか) を返す。
fn driven<O>(world: &mut World, now: u64) -> Result<(Vec<Effect>, (u32, bool)), Halt>
where
    O: for<'a> Operation<Args = (ComObject,), State<'a> = View<'a>, Ask = Effect, Next = Todo>,
{
    let mut view = world.view();
    view.now = Instant::from_nanos(now);
    let mut step = O::start(view, (THIS,))?;
    let mut asked = Vec::new();
    loop {
        match step {
            Step::Done(answer) => return Ok((asked, (answer.value, answer.error.is_some()))),
            Step::Ask(effect, todo) => {
                asked.push(effect);
                step = O::resume(world.view(), todo, 0)?;
            }
        }
    }
}

proptest! {
    #[test]
    fn run_pause_and_stop_answer_as_measured(at in 0_u64..50) {
        let mut empty = World::new(false);
        prop_assert_eq!(driven::<Transport<Running>>(&mut empty, at), Err(Halt::Refused(QuartzCase::EmptyGraph.into())));
        prop_assert_eq!(driven::<Transport<Pausing>>(&mut empty, at), Err(Halt::Refused(QuartzCase::EmptyGraph.into())));
        prop_assert_eq!(driven::<Transport<Stopping>>(&mut empty, at), Ok((vec![], (0, false))));
        let mut world = World::new(true);
        world.songs.files.insert(sake_host::SoundStream(1), vec![7]);
        prop_assert_eq!(driven::<Transport<Stopping>>(&mut world, at).unwrap().1, (0, false));
        let (asked, answer) = driven::<Transport<Running>>(&mut world, at).unwrap();
        prop_assert_eq!(answer, (S_FALSE, true));
        let plays = matches!(asked.first(), Some(Effect::Play { file, .. }) if *file == [7]);
        prop_assert!(plays);
        prop_assert_eq!(driven::<Transport<Running>>(&mut world, at).unwrap().1, (0, false));
        let (asked, answer) = driven::<Transport<Pausing>>(&mut world, at).unwrap();
        prop_assert_eq!(answer, (0, false));
        let closes = matches!(asked.first(), Some(Effect::Close(_)));
        prop_assert!(closes);
        prop_assert_eq!(driven::<Transport<Running>>(&mut world, at).unwrap().1, (0, false));
        prop_assert_eq!(driven::<Transport<Stopping>>(&mut world, at).unwrap().1, (0, true));
    }
}

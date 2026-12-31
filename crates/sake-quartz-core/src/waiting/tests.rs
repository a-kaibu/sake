use kome::{Deadline, Instant, WaitMode};
use proptest::prelude::*;
use sake_winapi::args::{ComObject, Millis};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};
use sake_winapi::wait::{Signals, Wait, Woken};

use super::{E_ABORT, GetEvent, Host, Script, Told, VFW_E_WRONG_STATE, WaitForCompletion};
use crate::cases::QuartzCase;
use crate::controls::tests::World;

/// グラフのポインタ。
const THIS: ComObject = ComObject(0x100);
/// 出力先。
const OUT: u32 = 0x2000;

/// 頼みに答えて、戻り値か待ちの頼みまで進める。
fn drive<O>(world: &mut World, mut step: Result<Step<Host, Script>, Halt>, until: Option<Instant>) -> Result<Result<u32, (Wait, Script)>, Halt>
where
    O: for<'a> Operation<State<'a> = crate::controls::View<'a>, Ask = Host, Next = Script>,
{
    loop {
        match step? {
            Step::Done(answer) => return Ok(Ok(answer.value)),
            Step::Ask(Host::Wait(wait), next) => return Ok(Err((wait, next))),
            Step::Ask(Host::Until(_), next) => step = O::resume(world.view(), next, Told::Until(until)),
            Step::Ask(Host::Do(_) | Host::Peeked, next) => step = O::resume(world.view(), next, Told::Nothing),
        }
    }
}

/// WaitForCompletion を `millis` で始めた結果。
fn waits(world: &mut World, millis: u32, until: Option<Instant>) -> Result<Result<u32, (Wait, Script)>, Halt> {
    let step = WaitForCompletion::start(world.view(), (THIS, Millis(millis), Va::new(OUT)));
    drive::<WaitForCompletion>(world, step, until)
}

#[test]
fn completion_is_reported_or_waited_for() {
    let mut idle = World::new(true);
    assert_eq!(waits(&mut idle, 100, None), Ok(Ok(VFW_E_WRONG_STATE)));
    assert_eq!(idle.word(), 0);

    let mut running = World::new(true);
    running.graphs.kind_mut(THIS.0).unwrap().song.as_mut().unwrap().1.run(Instant::from_nanos(0));
    assert_eq!(waits(&mut running, 0, None), Ok(Ok(E_ABORT)));
    let due = running.graphs.kind(THIS.0).unwrap().song.unwrap().1.due().unwrap();
    let Ok(Err((wait, next))) = waits(&mut running, 100, None) else { panic!("待つ") };
    assert_eq!(wait, Wait { signals: Signals::None, mode: WaitMode::Any, deadline: Deadline::At(due), alertable: false });
    let limit = Instant::from_nanos(1);
    let Ok(Err((sooner, _))) = waits(&mut running, 100, Some(limit)) else { panic!("待つ") };
    assert_eq!(sooner.deadline, Deadline::At(limit));
    let refused = WaitForCompletion::resume(running.view(), next, Told::Woke(Woken::Refused));
    assert_eq!(refused, Err(Halt::Exhausted(kome::Resource::Objects)));

    let mut silent = World::new(true);
    silent.graphs.kind_mut(THIS.0).unwrap().flags = 1;
    assert_eq!(waits(&mut silent, 0, None), Err(Halt::Refused(QuartzCase::WaitWithoutNotices.into())));
}

#[test]
fn an_event_is_taken_or_waited_for() {
    let mut world = World::new(true);
    let out = Va::new(OUT);
    let step = GetEvent::start(world.view(), (THIS, out, out, out, Millis(0)));
    assert_eq!(drive::<GetEvent>(&mut world, step, None), Ok(Ok(E_ABORT)));
    assert_eq!(world.word(), 0);
    let step = GetEvent::start(world.view(), (THIS, out, out, out, Millis(10)));
    assert_eq!(drive::<GetEvent>(&mut world, step, None), Err(Halt::Refused(QuartzCase::NotAnEvent.into())));
    let other = ComObject(0x104);
    let step = GetEvent::start(world.view(), (other, out, out, out, Millis(0)));
    assert_eq!(step, Err(Halt::Refused(QuartzCase::NotGraph.into())));
}

proptest! {
    #[test]
    fn the_wait_ends_at_the_earlier_of_the_song_and_the_limit(nanos in 1_u64..1_000) {
        let mut world = World::new(true);
        world.graphs.kind_mut(THIS.0).unwrap().song.as_mut().unwrap().1.run(Instant::from_nanos(0));
        let due = world.graphs.kind(THIS.0).unwrap().song.unwrap().1.due().unwrap();
        let limit = Instant::from_nanos(nanos);
        let waited = waits(&mut world, 100, Some(limit));
        let Ok(Err((wait, _))) = waited else { return Err(TestCaseError::fail("待つ")) };
        prop_assert_eq!(wait.deadline, Deadline::At(limit.min(due)));
    }
}

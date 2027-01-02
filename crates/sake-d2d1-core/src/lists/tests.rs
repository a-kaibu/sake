use proptest::prelude::*;
use sake_vector::form::{Format, PREMULTIPLIED};
use sake_vector::matrix::IDENTITY;
use sake_vector::real::Real;
use sake_winapi::args::ComObject;

use super::*;

struct World {
    target: Target,
    list: List,
    unpinned: u32,
}

impl Targets for World {
    fn drawn(&mut self, at: u32) -> Option<&mut Target> {
        (at == 1).then_some(&mut self.target)
    }
}

impl Lists for World {
    fn list(&mut self, at: u32) -> Option<&mut List> {
        (at == 2).then_some(&mut self.list)
    }

    fn unpin(&mut self, _at: u32) {
        self.unpinned = self.unpinned.wrapping_add(1);
    }
}

fn world(begun: bool) -> World {
    let format = Format { code: 87, alpha: PREMULTIPLIED };
    let mut target = Target::new(1, Place::Recording(2), ([0, 0], format), [DPI; 2]);
    if begun {
        target.scene.begin(target.state.tags);
    }
    World { target, list: List::default(), unpinned: 0 }
}

fn command(color: Pixel) -> Command {
    Command { world: IDENTITY, smooth: false, shape: Shape::Rect([Real::ZERO, Real::ZERO, Real::from_int(4), Real::from_int(4)]), color }
}

fn canvas(world: Matrix) -> Canvas {
    let area = sake_vector::image::Area::whole([16, 12].into());
    Canvas { pixels: [16, 12], area, matrix: world, world, scale: IDENTITY, smooth: false }
}

proptest! {
    #[test]
    fn cleared_lists_are_isolated(color in any::<Pixel>(), cleared in any::<bool>()) {
        let mut commands = vec![command(color)];
        if cleared {
            commands.insert(0, Command { shape: Shape::Whole, ..command(color) });
        }
        let made = steps(&commands, Replay { canvas: canvas(IDENTITY), offset: None }).unwrap();
        let layered = matches!(made.first(), Some(Step::PushLayer(_)));
        prop_assert_eq!(layered, cleared);
        prop_assert_eq!(matches!(made.last(), Some(Step::PopLayer)), cleared);
    }

    #[test]
    fn only_open_lists_take_commands(state in prop::sample::select(vec![State::Open, State::Closed, State::Broken]), color in any::<Pixel>()) {
        let mut list = List { state, ..List::default() };
        prop_assert_eq!(list.push(command(color)), state == State::Open);
        prop_assert_eq!(list.commands.len(), usize::from(state == State::Open));
    }

    #[test]
    fn closing_twice_breaks(pinned in any::<bool>()) {
        let mut world = world(true);
        world.list.pinned = pinned;
        let first = close(Listing { lists: &mut world }, (ComObject(2),));
        prop_assert_eq!(first, Ok(Answer::new(0)));
        prop_assert_eq!(world.unpinned, u32::from(pinned));
        prop_assert_eq!(world.list.state, State::Closed);
        let second = close(Listing { lists: &mut world }, (ComObject(2),));
        prop_assert_eq!(second, Ok(Answer::new(WRONG_STATE)));
        prop_assert_eq!(world.list.state, State::Broken);
        let unknown = close(Listing { lists: &mut world }, (ComObject(1),));
        prop_assert!(unknown.is_err());
    }

    #[test]
    fn drawing_an_open_list_breaks_it(closed in any::<bool>()) {
        let mut list = List { state: if closed { State::Closed } else { State::Open }, ..List::default() };
        prop_assert_eq!(list.replayable(), closed);
        prop_assert_eq!(list.state, if closed { State::Closed } else { State::Broken });
    }

    #[test]
    fn only_recording_targets_name_a_list(list in any::<u32>()) {
        let mut held = world(false).target;
        held.place = Place::Recording(list);
        prop_assert_eq!(recording(&held), Some(list));
        held.place = Place::Context;
        prop_assert_eq!(recording(&held), None);
    }

    #[test]
    fn only_plain_targets_record(dots in prop::sample::select(vec![96, 120])) {
        let mut held = world(false).target;
        held.dots = [Real::from_int(dots); 2];
        prop_assert_eq!(plain(&held).is_ok(), dots == 96);
    }

    #[test]
    fn recording_outside_a_frame_is_recorded(begun in any::<bool>(), open in any::<bool>(), color in any::<Pixel>()) {
        let mut world = world(begun);
        world.list.state = if open { State::Open } else { State::Closed };
        let answer = record(&mut world, Recorded { target: 1, list: 2 }, (Shape::Whole, color));
        prop_assert_eq!(answer, Ok(Answer::new(0)));
        prop_assert_eq!(world.list.commands.len(), usize::from(begun && open));
        prop_assert_eq!(world.target.scene.fault().is_some(), !(begun && open));
    }

    #[test]
    fn commands_replay_where_they_were_drawn(x in 0i32..8, color in any::<Pixel>(), moved in any::<bool>()) {
        let offset = Some([Real::from_int(x), Real::ZERO]);
        let still = Replay { canvas: canvas(IDENTITY), offset };
        let moved_only = placed(&command(color), still).unwrap();
        prop_assert!(moved_only.is_some());
        let mut world = IDENTITY;
        world[4] = Real::from_int(i32::from(moved));
        let both = placed(&command(color), Replay { canvas: canvas(world), offset });
        prop_assert_eq!(both.is_ok(), !moved);
        let whole = Command { shape: Shape::Whole, ..command(color) };
        let washed = placed(&whole, Replay { canvas: canvas(world), offset: None }).unwrap();
        prop_assert!(washed.is_some());
    }
}

proptest! {
    /// 残るのは描く先の開いた記録の参照だけで、他は順のまま放す。
    #[test]
    fn only_the_recording_list_stays_held(held in prop::collection::vec(0..4_u32, 0..8), recording in prop::option::of(0..4_u32)) {
        let mut kept = Vec::new();
        let mut released = Vec::new();
        for at in &held {
            if Some(*at) == recording { kept.push(*at) } else { released.push(*at) }
        }
        prop_assert_eq!(settled(held, recording), (kept, released));
    }
}

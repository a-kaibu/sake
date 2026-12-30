use sake_ordered::BTreeMap;
use sake_vector::form::{DPI, Format, PREMULTIPLIED};

use super::*;
use crate::tests::{put, words};

/// 1 番地の描画先の模型。
struct World {
    target: Target,
    image: Image,
}

impl Targets for World {
    fn drawn(&mut self, at: u32) -> Option<&mut Target> {
        (at == 1).then_some(&mut self.target)
    }
}

impl Frames for World {
    fn picture(&mut self, bitmap: u32) -> Option<&mut Image> {
        (bitmap == 2).then_some(&mut self.image)
    }
}

fn world(place: Place) -> (World, BTreeMap<u32, u8>) {
    let format = Format { code: 87, alpha: PREMULTIPLIED };
    let target = Target::new(9, place, ([1, 1], format), [DPI; 2]);
    let image = Image::new([1, 1], format).unwrap();
    let mut memory = (0x100..0x140).map(|at| (at, 0)).collect();
    put(&mut memory, 0x100, &[0; 16]);
    (World { target, image }, memory)
}

fn framing<'a>(world: &'a mut World, memory: &'a mut BTreeMap<u32, u8>) -> Framing<'a> {
    Framing { frames: world, guest: Guest::sole(memory) }
}

fn nothing() -> Returned {
    Returned { value: 0, blocks: Vec::new() }
}

/// 頼みと続き。
fn asked(stepped: Stepped) -> (Drawn, Framed) {
    match stepped.unwrap() {
        Step::Ask(ask, next) => (ask, next),
        done @ Step::Done(_) => panic!("頼む: {done:?}"),
    }
}

#[test]
fn a_frame_begins_and_swaps_the_parameters() {
    let (mut world, mut memory) = world(Place::Bitmap(2));
    let done = BeginDraw::start(framing(&mut world, &mut memory), (ComObject(1),));
    assert_eq!(done, Ok(Step::Done(Answer::new(0))));
    assert!(world.target.scene.drawing());
    assert!(BeginDraw::start(framing(&mut world, &mut memory), (ComObject(3),)).is_err());
}

#[test]
fn the_first_error_is_reported() {
    let (mut world, mut memory) = world(Place::Bitmap(2));
    let args = (ComObject(1), Va::new(0x100), Va::new(0));
    let (ask, next) = asked(EndDraw::start(framing(&mut world, &mut memory), args));
    assert_eq!(ask, Drawn::Settle(1));
    let (ask, next) = asked(EndDraw::resume(framing(&mut world, &mut memory), next, nothing()));
    assert_eq!(ask, Drawn::GiveBack { target: 1, kept: false });
    let done = EndDraw::resume(framing(&mut world, &mut memory), next, nothing());
    assert_eq!(done, Ok(Step::Done(Answer::new(WRONG_STATE))));
    let (_, next) = asked(Flush::start(framing(&mut world, &mut memory), args));
    let (ask, next) = asked(Flush::resume(framing(&mut world, &mut memory), next, nothing()));
    assert_eq!(ask, Drawn::GiveBack { target: 1, kept: false });
    let done = Flush::resume(framing(&mut world, &mut memory), next, nothing());
    assert_eq!(done, Ok(Step::Done(Answer::new(WRONG_STATE))));
    assert_eq!(words(&mut memory, 0x100, 2), [0, 0]);
}

#[test]
fn a_locked_wic_target_is_written_and_released() {
    let held = Held { lock: 0x120, data: 0x130, stride: 4 };
    let (mut world, mut memory) = world(Place::Wic { kind: 0, source: 0x120, bitmap: 2, held: Some(held) });
    world.target.scene.begin([0; 4]);
    put(&mut memory, 0x120, &[0x124]);
    put(&mut memory, 0x12C, &[0x77]);
    let args = (ComObject(1), Va::new(0), Va::new(0));
    let (_, next) = asked(EndDraw::start(framing(&mut world, &mut memory), args));
    let (_, next) = asked(EndDraw::resume(framing(&mut world, &mut memory), next, nothing()));
    let (ask, next) = asked(EndDraw::resume(framing(&mut world, &mut memory), next, nothing()));
    assert_eq!(ask, Drawn::Present(1));
    let (ask, next) = asked(EndDraw::resume(framing(&mut world, &mut memory), next, nothing()));
    let release = |ask: &Drawn| matches!(ask, Drawn::Call(invoke) if invoke.target == 0x77);
    assert!(release(&ask));
    let (ask, next) = asked(EndDraw::resume(framing(&mut world, &mut memory), next, nothing()));
    assert!(release(&ask));
    let done = EndDraw::resume(framing(&mut world, &mut memory), next, nothing());
    assert_eq!(done, Ok(Step::Done(Answer::new(0))));
    assert!(matches!(world.target.place, Place::Wic { held: None, .. }));
}

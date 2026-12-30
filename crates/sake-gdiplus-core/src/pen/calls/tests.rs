//! ペンを作る・消す性質。単位の受け付けは `sake-gdiplus-rules` が確かめる。

use proptest::prelude::*;

use super::*;
use crate::cases::GdiplusCase;
use crate::testing::{BASE, Mapped, PLACES, fault};

struct World {
    made: u32,
    pens: BTreeMap<u32, Pen>,
    memory: Mapped,
}

impl World {
    fn state(&mut self, running: bool) -> State<'_> {
        State { running, made: &mut self.made, pens: &mut self.pens, guest: self.memory.guest() }
    }
}

fn status(status: Status) -> Answer {
    Answer::new(status.code())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_pen_is_made_and_deleted(color: u32, width: u32, unit in 0_u32..8) {
        let width = Real::from_bits(width);
        let arguments = |out: u32| (Color(color), width, EnumNumber(unit), Va::new(out));
        let mut world = World { made: 0, pens: BTreeMap::new(), memory: Mapped::new(&[7; PLACES]) };
        prop_assert_eq!(create_pen(world.state(false), arguments(BASE)), Ok(status(Status::NotInitialized)));
        prop_assert_eq!(create_pen(world.state(true), arguments(0)), Ok(status(Status::InvalidParameter)));
        let expected = Pen::of(Spec { color, width, unit });
        let unwritable = create_pen(world.state(true), arguments(1));
        prop_assert_eq!(unwritable, expected.map_or(Ok(status(Status::InvalidParameter)), |_| Err(fault())));
        prop_assert!(world.pens.is_empty() && world.made == 0);
        let made = create_pen(world.state(true), arguments(BASE));
        if let Some(pen) = expected {
            prop_assert_eq!(made, Ok(status(Status::Ok)));
            let handle = GpPen(world.memory.read(BASE).unwrap_or(0));
            prop_assert_eq!(world.pens.get(&handle.0), Some(&pen));
            prop_assert_eq!(delete_pen(world.state(true), (GpPen(0),)), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(delete_pen(world.state(true), (handle,)), Ok(status(Status::Ok)));
            prop_assert_eq!(delete_pen(world.state(true), (handle,)), Err(Halt::Refused(GdiplusCase::UnknownObject.into())));
        } else {
            prop_assert_eq!(made, Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(world.memory.read(BASE), Some(0x0707_0707));
        }
        prop_assert!(world.pens.is_empty());
    }
}

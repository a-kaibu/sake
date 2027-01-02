use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::tests::words;

/// 番地 1 は面から作っていないビットマップ、2 はビットマップの描画先か筆か描き手、他は物でない。
struct Objects {
    value: u32,
    options: Option<u32>,
    painted: Painted,
    added: Vec<u32>,
}

impl References for Objects {
    fn add_ref(&mut self, at: u32) -> Result<u32, Halt> {
        self.added.push(at);
        Ok(1)
    }
}

impl Owners for Objects {
    fn factory(&self, at: u32) -> Option<u32> {
        (at == 2).then_some(self.value)
    }

    fn bitmap_options(&self, at: u32) -> Option<Backing<u32>> {
        match at {
            1 => Some(Backing::Own),
            2 => Some(self.options.map_or(Backing::Own, Backing::Surface)),
            _ => None,
        }
    }

    fn window(&self, at: u32) -> Option<u32> {
        (at == 2).then_some(self.value)
    }

    fn target_bitmap(&self, at: u32) -> Option<u32> {
        (at == 2).then_some(self.value)
    }

    fn brush_bitmap(&self, at: u32) -> Option<u32> {
        (at == 2).then_some(self.value)
    }

    fn painted(&self, at: u32) -> Option<Painted> {
        (at == 2).then_some(self.painted)
    }
}

struct World {
    objects: Objects,
    memory: BTreeMap<u32, u8>,
}

fn world(value: u32, options: Option<u32>, matrix: [u32; 6]) -> World {
    let painted = Painted { unsnapped: value & 1 == 1, matrix, dots: [Real::from_bits(0x4340_0000), Real::from_bits(0x42C0_0000)] };
    let objects = Objects { value, options, painted, added: Vec::new() };
    World { objects, memory: (0x100..0x120).map(|at| (at, 0xEE)).collect() }
}

impl World {
    fn held(&mut self) -> Held<'_> {
        Held { owners: &mut self.objects, guest: Guest::sole(&mut self.memory) }
    }
}

const DONE: Result<Answer, Halt> = Ok(Answer::new(0));
const OUT: Va = Va::new(0x100);

proptest! {
    #[test]
    fn owners_are_handed_out(value in 0u32..5) {
        let mut world = world(value, None, [0; 6]);
        let this = ComObject(2);
        for call in [get_factory, get_target_bitmap, get_brush_bitmap] {
            world.objects.added.clear();
            prop_assert_eq!(call(world.held(), (this, OUT)), DONE);
            prop_assert_eq!(words(&mut world.memory, 0x100, 1), vec![value]);
            let counted = if value == 0 { Vec::new() } else { vec![value] };
            prop_assert_eq!(&world.objects.added, &counted);
            prop_assert!(call(world.held(), (ComObject(3), OUT)).is_err());
            prop_assert!(call(world.held(), (this, Va::new(0))).is_err());
        }
    }

    #[test]
    fn options_and_windows(value in any::<u32>(), options in proptest::option::of(any::<u32>())) {
        let mut world = world(value, options, [0; 6]);
        let this = ComObject(2);
        prop_assert_eq!(get_hwnd(world.held(), (this,)), Ok(Answer::new(value)));
        prop_assert!(get_hwnd(world.held(), (ComObject(1),)).is_err());
        let answered = get_options(world.held(), (this,));
        match options {
            Some(options) => prop_assert_eq!(answered, Ok(Answer::new(options))),
            None => prop_assert!(answered.is_err()),
        }
        prop_assert!(get_options(world.held(), (ComObject(1),)).is_err());
        prop_assert!(get_options(world.held(), (ComObject(3),)).is_err());
    }

    #[test]
    fn painters_answer(value in any::<u32>(), matrix in any::<[u32; 6]>()) {
        let mut world = world(value, None, matrix);
        let this = ComObject(2);
        let context = Va::new(0);
        prop_assert_eq!(snapping_disabled(world.held(), (this, context, OUT)), DONE);
        prop_assert_eq!(words(&mut world.memory, 0x100, 1), vec![value & 1]);
        prop_assert_eq!(current_transform(world.held(), (this, context, OUT)), DONE);
        prop_assert_eq!(words(&mut world.memory, 0x100, 6), matrix.to_vec());
        prop_assert_eq!(pixels_per_dip(world.held(), (this, context, OUT)), DONE);
        prop_assert_eq!(words(&mut world.memory, 0x100, 1), vec![0x4000_0000]);
        prop_assert!(pixels_per_dip(world.held(), (ComObject(3), context, OUT)).is_err());
        prop_assert!(current_transform(world.held(), (this, context, context)).is_err());
    }
}

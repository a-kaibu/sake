use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_vector::form::Format;

use super::*;
use crate::tests::put as place;

/// 番地 1 は描画先。
struct One(Target);

impl Targets for One {
    fn drawn(&mut self, at: u32) -> Option<&mut Target> {
        (at == 1).then_some(&mut self.0)
    }
}

struct World {
    targets: One,
    memory: BTreeMap<u32, u8>,
}

fn world(at: Place) -> World {
    let target = Target::new(1, at, ([64, 64], Format { code: 87, alpha: 1 }), [Real::from_int(96); 2]);
    let mut memory: BTreeMap<u32, u8> = (0x100..0x110).map(|at| (at, 0)).collect();
    place(&mut memory, 0x100, &[0, 0, 0x4100_0000, 0x4100_0000]);
    World { targets: One(target), memory }
}

impl World {
    fn clipping(&mut self) -> Clipping<'_> {
        Clipping { targets: &mut self.targets, guest: Guest::sole(&mut self.memory) }
    }
}

const TARGET: ComObject = ComObject(1);
const RECT: Va = Va::new(0x100);
const DONE: Result<Answer, Halt> = Ok(Answer::new(0));

proptest! {
    #[test]
    fn clips_are_pushed_only_while_drawing(mode in 0u32..4, begun in any::<bool>()) {
        let mut world = world(Place::Bitmap(2));
        if begun {
            world.targets.0.scene.begin(world.targets.0.state.tags);
        }
        prop_assert_eq!(push_axis_aligned_clip(world.clipping(), (TARGET, RECT, EnumNumber(mode))), DONE);
        let pushed = begun && mode <= LAST_SMOOTHING;
        prop_assert_eq!(world.targets.0.scene.depth() == 1, pushed);
        prop_assert_eq!(pop_axis_aligned_clip(world.clipping(), (TARGET,)), DONE);
        prop_assert_eq!(world.targets.0.scene.depth(), 0);
        prop_assert!(push_axis_aligned_clip(world.clipping(), (ComObject(2), RECT, EnumNumber(mode))).is_err());
        prop_assert!(push_axis_aligned_clip(world.clipping(), (TARGET, Va::new(0), EnumNumber(mode))).is_err());
        prop_assert!(pop_axis_aligned_clip(world.clipping(), (ComObject(2),)).is_err());
    }

    #[test]
    fn contexts_without_a_target_record_the_fault(mode in 0u32..2) {
        let mut world = world(Place::Context);
        world.targets.0.scene.begin(world.targets.0.state.tags);
        prop_assert_eq!(push_axis_aligned_clip(world.clipping(), (TARGET, RECT, EnumNumber(mode))), DONE);
        prop_assert_eq!(world.targets.0.scene.depth(), 0);
        prop_assert!(world.targets.0.scene.fault().is_some());
    }
}

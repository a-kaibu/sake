//! 効果の引数の性質: 受けた引数が読み返せること、拒んだ指定が何も変えないこと。

use proptest::prelude::*;

use super::*;
use crate::testing::{BASE, Mapped, PLACES};

const SECOND: u32 = BASE + 16;

struct World {
    made: u32,
    effects: BTreeMap<u32, Blur>,
    memory: Mapped,
}

impl World {
    fn new() -> World {
        World { made: 0, effects: BTreeMap::new(), memory: Mapped::new(&[0; PLACES]) }
    }

    fn state(&mut self) -> State<'_> {
        State { running: true, made: &mut self.made, effects: &mut self.effects, guest: self.memory.guest() }
    }

    fn blur(&mut self) -> GpEffect {
        let words = [0x633c_80a4, 0x482b_1843, 0x28be_f29e, 0xd4fd_c534];
        let made = create_effect(self.state(), (GuidValue::Words(words), HandleOut::narrow(Va::new(BASE))));
        assert_eq!(made, Ok(answer(Status::Ok)));
        GpEffect(self.memory.read(BASE).unwrap_or(0))
    }
}

proptest! {
    #[test]
    fn an_effect_keeps_its_parameters(radius in 0.0_f32..=256.0, expand: u32, size in 0_u32..20) {
        let mut world = World::new();
        let effect = world.blur();
        prop_assert_eq!(get_effect_parameter_size(world.state(), (effect, Va::new(SECOND))), Ok(answer(Status::Ok)));
        prop_assert_eq!(world.memory.read(SECOND), Some(8));
        world.memory.put_words(SECOND, &[radius.to_bits()]).unwrap();
        world.memory.put_words(SECOND + 4, &[expand]).unwrap();
        let set = set_effect_parameters(world.state(), (effect, Va::new(SECOND), DataLength(size)));
        prop_assert_eq!(set, Ok(answer(if size == 8 { Status::Ok } else { Status::InvalidParameter })));
        let kept = if size == 8 { [radius.to_bits(), expand] } else { Blur::default().words() };
        world.memory.put_words(BASE, &[8]).unwrap();
        prop_assert_eq!(get_effect_parameters(world.state(), (effect, Va::new(BASE), Va::new(SECOND))), Ok(answer(Status::Ok)));
        prop_assert_eq!([world.memory.read(SECOND), world.memory.read(SECOND + 4)], kept.map(Some));
        prop_assert_eq!(delete_effect(world.state(), (effect,)), Ok(answer(Status::Ok)));
        prop_assert!(world.effects.is_empty());
    }
}

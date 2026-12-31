use super::*;
use crate::effects::Effect;

proptest! {
    #[test]
    fn command_lists_start_empty(address in any::<u32>()) {
        let mut world = world();
        prop_assert_eq!(kept(CreateCommandList::start(world.maker(), (TARGET, OUT))), Some(Kept::List));
        prop_assert!(CreateCommandList::start(world.maker(), (STOPS, OUT)).is_err());
        let Ok(Step::Ask(_, next)) = CreateCommandList::start(world.maker(), (TARGET, OUT)) else { return Err(TestCaseError::fail("頼まない")) };
        prop_assert_eq!(CreateCommandList::resume(world.maker(), next, address), Ok(Step::Done(Answer::new(0))));
    }

    #[test]
    fn effects_start_with_their_values(clsid in prop::sample::select(vec![[0x61C2_3C20_u32, 0x4D8E_AE69, 0x0750_CF94, 0xF238_F68D], [0x921F_03D6, 0x47DF_641C, 0xBBB4_2D85, 0x11AE_5361], [0; 4]])) {
        let mut world = world();
        place(&mut world.memory, 0x100, &clsid);
        let mut id = [0; 16];
        for (held, byte) in id.iter_mut().zip(clsid.into_iter().flat_map(u32::to_le_bytes)) {
            *held = byte;
        }
        match Effect::of(id) {
            Some(effect) => prop_assert_eq!(kept(CreateEffect::start(world.maker(), (TARGET, FROM, OUT))), Some(Kept::Effect(effect))),
            None => prop_assert!(CreateEffect::start(world.maker(), (TARGET, FROM, OUT)).is_err()),
        }
        prop_assert!(CreateEffect::start(world.maker(), (STOPS, FROM, OUT)).is_err());
    }
}

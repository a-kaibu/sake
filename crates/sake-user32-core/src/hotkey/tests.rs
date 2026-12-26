//! 実機の記録 (guest/smallwin.golden) の手と、どの登録の列でも成り立つ性質の試験。

use proptest::prelude::{ProptestConfig, Strategy, prop_assert_eq, proptest};

use super::{Chord, HotKeys, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, Pressed, Strike, Taken, Unregistered};

const BOTH: u32 = MOD_CONTROL | MOD_SHIFT;

fn chord(modifiers: u32, vk: u32) -> Chord {
    Chord { modifiers, vk }
}

#[test]
fn the_record_of_the_same_id_keeps_both_chords() {
    let mut keys = HotKeys::default();
    assert_eq!(keys.register('a', 1, chord(BOTH, 0x51)), Ok(()));
    assert_eq!(keys.register('a', 1, chord(BOTH, 0x57)), Ok(()));
    assert_eq!(keys.register('a', 2, chord(BOTH, 0x57)), Err(Taken));
    assert_eq!(keys.register('a', 4, chord(BOTH, 0x51)), Err(Taken));
    assert_eq!(keys.press(Chord { modifiers: BOTH, vk: 0x57 }, false), Pressed::Struck(Strike { target: 'a', id: 1, lparam: 0x0057_0006 }));
    assert_eq!(keys.press(Chord { modifiers: BOTH, vk: 0x51 }, false), Pressed::Struck(Strike { target: 'a', id: 1, lparam: 0x0051_0006 }));
    assert_eq!(keys.unregister('a', 1), Ok(()));
    assert_eq!(keys.unregister('a', 1), Err(Unregistered));
}

#[test]
fn modifiers_must_match_and_norepeat_holds() {
    let mut keys = HotKeys::default();
    assert_eq!(keys.register('t', 6, chord(MOD_NOREPEAT | MOD_CONTROL, 0x52)), Ok(()));
    assert_eq!(keys.press(Chord { modifiers: BOTH, vk: 0x52 }, false), Pressed::Passed);
    assert!(!keys.release(0x52));
    assert_eq!(keys.press(Chord { modifiers: MOD_CONTROL, vk: 0x52 }, false), Pressed::Struck(Strike { target: 't', id: 6, lparam: 0x0052_0002 }));
    assert_eq!(keys.press(Chord { modifiers: MOD_CONTROL, vk: 0x52 }, true), Pressed::Held);
    assert!(keys.release(0x52));
    assert!(!keys.release(0x52));
}

fn steps() -> impl Strategy<Value = Vec<(u8, u8, u32, u32, u32)>> {
    proptest::collection::vec((0u8..3, 0u8..3, 0u32..3, 0u32..8, 0x41u32..0x44), 0..40)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// どの列でも、登録できるのはまだ無いキーの組だけで、押して届く送り先はその組を登録したもの。
    #[test]
    fn registry_agrees_with_a_model(steps in steps()) {
        let mut keys = HotKeys::default();
        let mut model: Vec<(u8, u32, u32, u32)> = Vec::new();
        for (act, target, id, modifiers, vk) in steps {
            match act {
                0 => {
                    let free = !model.iter().any(|one| one.2 == modifiers && one.3 == vk);
                    prop_assert_eq!(keys.register(target, id, chord(modifiers, vk)).is_ok(), free);
                    if free {
                        model.push((target, id, modifiers, vk));
                    }
                }
                1 => {
                    let had = model.iter().any(|one| one.0 == target && one.1 == id);
                    prop_assert_eq!(keys.unregister(target, id).is_ok(), had);
                    model.retain(|one| one.0 != target || one.1 != id);
                }
                _ => {
                    let owner = model.iter().find(|one| one.2 == modifiers && one.3 == vk).map(|one| (one.0, one.1));
                    let struck = match keys.press(Chord { modifiers, vk }, false) {
                        Pressed::Struck(strike) => Some((strike.target, strike.id)),
                        Pressed::Passed | Pressed::Held => None,
                    };
                    prop_assert_eq!(struck, owner);
                    prop_assert_eq!(keys.release(vk), owner.is_some());
                }
            }
        }
    }
}

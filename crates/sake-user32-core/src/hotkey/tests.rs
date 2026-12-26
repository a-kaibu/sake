//! 実機の記録 (guest/smallwin.golden) の手と、どの登録の列でも成り立つ性質の試験。

use proptest::prelude::{ProptestConfig, Strategy, prop_assert, prop_assert_eq, proptest};

use super::{Chord, HotKeys, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, Modifying, Pressed, Strike, Taken, Unregistered, known_modifiers, release_lparam};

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
    proptest::collection::vec((0u8..4, 0u8..3, 0u32..3, 0u32..8, 0x41u32..0x44), 0..40)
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
                2 => {
                    keys.forget(|one| one == target);
                    model.retain(|one| one.0 != target);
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

proptest! {
    #[test]
    fn modifier_flags_name_exactly_the_keys_held(shift: bool, control: bool, alt: bool, win: bool) {
        let flags = Modifying { shift, control, alt, win }.flags();
        for (down, flag) in [(shift, MOD_SHIFT), (control, MOD_CONTROL), (alt, MOD_ALT), (win, MOD_WIN)] {
            prop_assert_eq!(flags & flag != 0, down);
        }
        prop_assert!(known_modifiers(flags | MOD_NOREPEAT));
    }

    #[test]
    fn known_modifiers_are_the_five_flags(modifiers: u32) {
        let others = modifiers & !(MOD_ALT | MOD_CONTROL | MOD_SHIFT | MOD_WIN | MOD_NOREPEAT);
        prop_assert_eq!(known_modifiers(modifiers), others == 0);
    }

    #[test]
    fn only_a_swallowed_key_loses_the_previous_state_bit(lparam: u32) {
        prop_assert_eq!(release_lparam(lparam, false), lparam);
        prop_assert_eq!(release_lparam(lparam, true) & (1 << 30), 0);
        prop_assert_eq!(release_lparam(lparam, true) | (lparam & (1 << 30)), lparam);
    }
}

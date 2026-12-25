use proptest::prelude::*;

use super::*;

/// 受ける説明。
const GOOD: [u32; 12] = [64, 32, 0x1C, 0, 1, 0, 0x20, 1, 0, 0, 0, 0];

/// `GOOD` の `at` 番目を `value` にした説明。
fn with(at: usize, value: u32) -> [u32; 12] {
    let mut desc = GOOD;
    if let Some(word) = desc.get_mut(at) {
        *word = value;
    }
    desc
}

#[test]
fn measured_refusals() {
    assert_eq!(check(GOOD, ALPHA_UNSPECIFIED), Ok(()));
    assert_eq!(check(with(4, 0), 0), Err(Flaw::Late(E_INVALIDARG)));
    assert_eq!(check(with(7, 0), 0), Err(Flaw::Late(INVALID_CALL)));
    assert_eq!(check(with(7, 17), 0), Err(Flaw::Late(INVALID_CALL)));
    assert_eq!(check(with(9, 2), 0), Err(Flaw::Early(INVALID_CALL)));
    assert_eq!(check(with(9, 3), 0), Err(Flaw::Early(INVALID_CALL)));
    assert_eq!(check(with(2, 0), 0), Err(Flaw::Late(E_INVALIDARG)));
}

proptest! {
    #[test]
    fn accepted_descriptions_have_sound_words(desc in any::<[u32; 12]>(), alpha in any::<u32>()) {
        if check(desc, alpha).is_ok() {
            let [_, height, _, stereo, samples, quality, usage, buffers, _, effect, blend, flags] = desc;
            prop_assert!(stereo == 0 && quality == 0 && blend == alpha && flags & !MODE_SWITCH == 0);
            prop_assert!((1..=16).contains(&buffers) && matches!(samples, 1 | 4));
            prop_assert!(!flips(effect) || buffers >= 2 && samples == 1);
            prop_assert!(height != 0 || desc[0] == 0);
            prop_assert_eq!(usage & !0x4B0, 0);
        }
    }

    #[test]
    fn the_legacy_words_move_into_the_two_descriptions(words in any::<[u32; 15]>()) {
        let made = legacy(words);
        let [width, height, numerator, denominator, format, lines, stretching, samples, quality, usage, buffers, window, windowed, effect, flags] = words;
        prop_assert_eq!(made.window, window);
        prop_assert_eq!(made.desc, [width, height, format, 0, samples, quality, usage, buffers, 0, effect, ALPHA_IGNORE, flags]);
        prop_assert_eq!(made.full, [numerator, denominator, lines, stretching, windowed]);
    }

    #[test]
    fn bindings_follow_the_usage_bits(usage in any::<u32>()) {
        let bind = usage_bind(usage);
        prop_assert_eq!(bind & BIND_SHADER != 0, usage & USE_SHADER != 0);
        prop_assert_eq!(bind & BIND_TARGET != 0, usage & USE_TARGET != 0);
        prop_assert_eq!(bind & BIND_UNORDERED != 0, usage & USE_UNORDERED != 0);
        prop_assert_eq!(bind & !(BIND_SHADER | BIND_TARGET | BIND_UNORDERED), 0);
    }

    #[test]
    fn a_zero_width_takes_the_client_size(height in any::<u32>(), client in any::<[u32; 2]>()) {
        let made = sized([0, height], client);
        prop_assert_eq!(made, (client[0] != 0 && client[1] != 0).then_some(client));
    }
}

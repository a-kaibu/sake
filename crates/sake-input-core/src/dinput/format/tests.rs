use proptest::prelude::*;

use crate::dinput::guids::AXES;
use crate::dinput::keyboard::{Header, header, is_key};
use crate::dinput::layout::Moves;
use crate::dinput::mouse::{is_mouse, is_part, late, state};

/// `c_dfDIKeyboard` と `c_dfDIMouse` の頭。
const KEYBOARD: [u32; 6] = [24, 16, 2, 256, 256, 0x1000];
const MOUSE: [u32; 6] = [24, 16, 2, 16, 7, 0x2000];

/// `c_dfDIMouse` の七つのオブジェクト。
fn mouse_objects() -> [(Option<[u8; 16]>, [u32; 3]); 7] {
    let [x, y, z] = AXES;
    [
        (Some(x), [0, 0x00FF_FF03, 0]),
        (Some(y), [4, 0x00FF_FF03, 0]),
        (Some(z), [8, 0x80FF_FF03, 0]),
        (None, [12, 0x00FF_FF0C, 0]),
        (None, [13, 0x00FF_FF0C, 0]),
        (None, [14, 0x80FF_FF0C, 0]),
        (None, [15, 0x80FF_FF0C, 0]),
    ]
}

/// 語 `at` を `change` だけ変えた並び。
fn changed<const N: usize>(mut words: [u32; N], at: usize, change: u32) -> [u32; N] {
    if let Some(word) = words.get_mut(at) {
        *word ^= change;
    }
    words
}

/// 語を変える値。小さい変え方 (一つ違いや 0 になる変え方) と、どれでも。
fn changes() -> impl Strategy<Value = u32> {
    prop_oneof![Just(1u32), 1..=512u32, 1..=u32::MAX]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 頭は表の番地の他のどの語を変えても受けない。
    #[test]
    fn a_header_with_a_changed_word_is_refused(at in 0..5usize, change in changes()) {
        prop_assert_eq!(header(KEYBOARD), Header::Keyboard(0x1000));
        prop_assert!(is_mouse(MOUSE));
        prop_assert!(!matches!(header(changed(KEYBOARD, at, change)), Header::Keyboard(_)));
        prop_assert!(!is_mouse(changed(MOUSE, at, change)));
    }

    /// キーとマウスのオブジェクトは、番号の通りのものだけを受ける。
    #[test]
    fn objects_are_accepted_only_in_their_places(index in 0..=255u8, other in 0..7u32, at in 0..3usize, change in changes()) {
        let key = [u32::from(index), 0x8000_000C | u32::from(index) << 8, 0];
        prop_assert!(is_key(index, key));
        prop_assert!(!is_key(index, changed(key, at, change)));
        let objects = mouse_objects();
        for (number, (guid, words)) in (0u32..).zip(objects) {
            prop_assert!(is_part(number, guid, words));
            prop_assert!(!is_part(number, guid, changed(words, at, change)));
            let same = objects.get(usize::try_from(other).map_err(|_| TestCaseError::fail("番号"))?) == Some(&(guid, words));
            prop_assert_eq!(is_part(other, guid, words), same);
        }
    }

    /// 状態は三つの軸の語と、三つのボタンと 0。後ろの半分に置く形は前の半分が 0。
    #[test]
    fn states_hold_the_moves_in_order(moved in any::<[i32; 3]>(), buttons in any::<[u8; 3]>()) {
        let [x, y, wheel] = moved;
        let state = state(Moves { x, y, wheel }, buttons);
        for (bytes, value) in state.as_chunks::<4>().0.iter().zip(moved) {
            prop_assert_eq!(i32::from_le_bytes(*bytes), value);
        }
        prop_assert_eq!(state.get(12..), Some(&[buttons[0], buttons[1], buttons[2], 0][..]));
        prop_assert_eq!(u64::from_le_bytes(late(x)), u64::from(x.cast_unsigned()) << 32);
    }
}

use proptest::prelude::*;
use sake_scene::keys::{Chord, Held, Named, Plain, Tapped};

use super::{Motion, Stroke};
use crate::keyboard::symbols;

proptest! {
    /// どの組も打鍵になり、押したキーは全て逆の順に離れて、終わりに何も残らない。
    #[test]
    fn every_chord_presses_and_releases_in_order(at in 0..Named::ALL.len(), control: bool, shift: bool, alt: bool) {
        let chord = Chord { held: Held { control, shift, alt }, key: Tapped::Named(Named::ALL[at]) };
        let presses = Stroke::pressing(chord).unwrap().presses();
        let mut down = Vec::new();
        for press in &presses {
            match press.motion {
                Motion::Down => down.push(press.code),
                Motion::Up => prop_assert_eq!(down.pop(), Some(press.code)),
            }
        }
        prop_assert!(down.is_empty());
        // 主のキーと押している修飾は、一度押して一度離す。
        let keys = [true, control, shift, alt].into_iter().filter(|&held| held).count();
        prop_assert_eq!(presses.len(), keys.saturating_mul(2));
    }

    /// 英小文字と数字のキーの打鍵は、その文字を記号に持つキーを押す。
    #[test]
    fn a_plain_key_carries_its_letter(text in "[a-z0-9]") {
        let letter = text.as_bytes()[0];
        let chord = Chord { held: Held::default(), key: Tapped::Plain(Plain::new(letter).unwrap()) };
        let presses = Stroke::pressing(chord).unwrap().presses();
        prop_assert_eq!(symbols(presses[0].code)[0], u32::from(letter));
    }
}

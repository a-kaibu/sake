use sake_scene::keys::{Chord, Named};

use super::strokes;

#[test]
fn held_keys_wrap_the_key() {
    let events = strokes("ctrl+shift+a".parse().unwrap()).unwrap();
    let keys: Vec<_> = events.iter().map(|&(vk, _, down)| (vk.0, down)).collect();
    assert_eq!(keys, [(0x10, true), (0x11, true), (0x41, true), (0x41, false), (0x11, false), (0x10, false)]);
}

#[test]
fn every_named_and_plain_key_has_a_stroke() {
    let plain = (b'a'..=b'z').chain(b'0'..=b'9').map(|letter| char::from(letter).to_string());
    for name in Named::ALL.map(|named| named.name().to_owned()).into_iter().chain(plain) {
        let chord: Chord = name.parse().unwrap();
        assert_eq!(strokes(chord).unwrap().len(), 2, "{name}");
    }
}

#[test]
fn alt_chords_are_refused() {
    assert!(strokes("alt+f".parse().unwrap()).is_err());
}

use proptest::prelude::*;

use super::Indexed;

#[test]
fn missing_colors_are_white() {
    let indexed = Indexed::new(&[0x0102_0304], vec![0, 1, 255]);
    assert_eq!(indexed.expanded(), [4, 3, 2, 1, 255, 255, 255, 255, 255, 255, 255, 255]);
}

#[test]
fn colors_follow_the_indices() {
    let indexed = Indexed::new(&[0xFF00_0001, 0x8000_0200], vec![1, 0]);
    assert_eq!(indexed.expanded(), [0, 2, 0, 0x80, 1, 0, 0, 0xFF]);
}

#[test]
fn the_key_clears_its_entry() {
    let indexed = Indexed::new(&[0xFF11_2233, 0xFF44_5566], Vec::new());
    let entries = indexed.entries(0xFF11_2233);
    assert_eq!(entries.len(), 1024);
    assert_eq!(entries.get(..8), Some([0, 0, 0, 0, 0x44, 0x55, 0x66, 0xFF].as_slice()));
}

proptest! {
    #[test]
    fn the_chosen_entry_has_the_pixels_color(colors in prop::collection::vec(any::<u32>(), 1..8), indices in prop::collection::vec(0_u8..10, 0..16), key in any::<u32>()) {
        let indexed = Indexed::new(&colors, indices);
        let entries = indexed.entries(key);
        let chosen = indexed.a8p8(key);
        let expanded = indexed.expanded();
        for (pixel, color) in chosen.as_chunks::<2>().0.iter().zip(expanded.as_chunks::<4>().0) {
            let [number, alpha] = *pixel;
            let [blue, green, red, original] = *color;
            let cleared = key != 0 && u32::from_le_bytes(*color) == key;
            let wanted = if cleared { [0, 0, 0] } else { [red, green, blue] };
            let at = usize::from(number).checked_mul(4).and_then(|at| entries.get(at..)).and_then(<[u8]>::first_chunk::<3>);
            prop_assert_eq!(at, Some(&wanted));
            prop_assert_eq!(alpha, if cleared { 0 } else { original });
        }
    }
}

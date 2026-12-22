//! 大きさの変わった面の画素の試験。

use proptest::prelude::{any, prop_assert_eq, proptest};

use super::Canvas;

proptest! {
    #[test]
    fn a_resized_form_keeps_its_pixels(before in (0..6u32, 0..6u32), after in (0..6u32, 0..6u32), fill in any::<u8>()) {
        let pixel = |x: u32, y: u32| fill.wrapping_add(y.saturating_mul(6).saturating_add(x).to_le_bytes()[0]) | 1;
        let old: Vec<u8> = (0..before.1).flat_map(|y| (0..before.0).flat_map(move |x| [pixel(x, y); 4])).collect();
        let mut canvas = Canvas::Painted(old.clone());
        canvas.reflow(before, after);
        let new = canvas.lend(std::mem::take);
        if old.is_empty() {
            prop_assert_eq!(new.len(), 0);
        } else {
            let expected: Vec<u8> = (0..after.1).flat_map(|y| (0..after.0).flat_map(move |x| [if x < before.0 && y < before.1 { pixel(x, y) } else { 0 }; 4])).collect();
            prop_assert_eq!(new, expected);
        }
    }
}

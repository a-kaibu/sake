use proptest::prelude::*;
use sake_geom::Size;

use super::{Shape, unpacked};

fn shape(width: u32, height: u32, step: usize) -> Shape {
    Shape { size: Size { width, height }, step, packed: true }
}

#[test]
fn a_run_may_not_cross_a_row() {
    assert_eq!(unpacked(&[0x81, 7, 0x81, 8], shape(2, 2, 1)), Some(vec![7, 7, 8, 8]));
    assert_eq!(unpacked(&[0x83, 7], shape(2, 2, 1)), None);
    assert_eq!(unpacked(&[0x81, 7, 0x01, 8], shape(2, 2, 1)), None);
}

proptest! {
    #[test]
    fn unpacked_pixels_have_the_pictures_size(data in prop::collection::vec(any::<u8>(), 0..64), width in 0u32..8, height in 0u32..8, step in 1usize..5, packed in any::<bool>()) {
        let made = unpacked(&data, Shape { size: Size { width, height }, step, packed });
        let whole = usize::try_from(width.saturating_mul(height)).ok().and_then(|pixels| pixels.checked_mul(step));
        if let Some(made) = made {
            prop_assert_eq!(Some(made.len()), whole);
        }
    }
}

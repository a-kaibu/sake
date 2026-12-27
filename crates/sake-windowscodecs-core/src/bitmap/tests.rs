use std::num::NonZeroU32;

use proptest::prelude::*;
use sake_image::{Format, Size};

use super::*;

fn bitmap(pixels: Pixels, locks: Locks) -> Bitmap {
    Bitmap { size: Size { width: 1, height: 1 }, format: Format::Bgra32, resolution: [0; 4], palette: None, locks, pixels }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 源を持つビットマップはその一つを参照し、書く据え付けの間は読めない。
    #[test]
    fn a_bitmap_holds_its_source(source in 1_u32.., shared in 1_u32..8) {
        let held = Held { at: source, stride: 4 };
        let cases = [
            (Pixels::Held(held), Vec::new(), None),
            (Pixels::Pending(source), vec![source], None),
            (Pixels::View(source), vec![source], None),
            (Pixels::Section { held, view: source }, Vec::new(), None),
            (Pixels::Guest(source), Vec::new(), Some(source)),
        ];
        for (pixels, holds, guest) in cases {
            let made = bitmap(pixels, Locks::Free);
            prop_assert_eq!(made.holds(), holds);
            prop_assert_eq!(made.guest(), guest);
        }
        let pixels = Pixels::Held(held);
        prop_assert_eq!(bitmap(pixels, Locks::Free).readable(), Ok(()));
        prop_assert_eq!(bitmap(pixels, Locks::Shared(NonZeroU32::new(shared).unwrap())).readable(), Ok(()));
        prop_assert_eq!(bitmap(pixels, Locks::Exclusive).readable(), Err(Refusal::AlreadyLocked));
        let lock = Lock { bitmap: source, size: Size { width: 1, height: 1 }, format: Format::Bgra32, stride: 4, at: 0, bytes: 4, place: Place::Inside };
        prop_assert_eq!(lock.bitmap(), source);
    }
}

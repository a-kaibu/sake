use proptest::prelude::*;
use sake_winapi::args::{DataLength, Span};

use super::*;

proptest! {
    #[test]
    fn bitmaps_are_checked_and_copied(width in 1u32..4, height in 1u32..4, copied in any::<bool>(), alpha in 0u32..6) {
        let mut world = world();
        // B8G8R8A8_UNORM と透けの扱いと、点の数 0。
        place(&mut world.memory, 0x100, &[87, alpha, 0, 0]);
        let from = if copied { Va::new(0x130) } else { NULL };
        let asked = |pitch| (TARGET, Span(width), Span(height), from, DataLength(pitch), FROM, OUT);
        match CreateBitmap::start(world.maker(), asked(16)) {
            Ok(Step::Ask(Keeping { device, kept: Kept::Pixels { image, dots } }, next)) => {
                prop_assert_eq!(device, 7);
                prop_assert_eq!(image.pixels(), [width, height]);
                prop_assert_eq!(dots, [Real::from_int(96); 2]);
                let done = CreateBitmap::resume(world.maker(), next, 0x55);
                prop_assert_eq!(done, Ok(Step::Done(Answer::new(S_OK))));
                prop_assert_eq!(read(&mut world.memory, 0x170, 1), vec![0x55]);
            }
            Ok(Step::Done(answer)) => {
                prop_assert_ne!(answer.value, S_OK);
                prop_assert_eq!(read(&mut world.memory, 0x170, 1), vec![0]);
            }
            Ok(Step::Ask(..)) => prop_assert!(false),
            Err(_) => {}
        }
        if copied {
            let empty = CreateBitmap::start(world.maker(), asked(0));
            prop_assert!(!matches!(empty, Ok(Step::Ask(..))));
        }
        let missing = (ComObject(2), Span(width), Span(height), NULL, DataLength(0), FROM, OUT);
        let missing = CreateBitmap::start(world.maker(), missing);
        prop_assert!(missing.is_err());
    }
}

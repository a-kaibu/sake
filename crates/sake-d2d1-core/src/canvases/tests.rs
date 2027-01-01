use proptest::prelude::*;

use sake_vector::figure::{Figure, Outline};
use sake_vector::form::{DPI, IGNORED};

use super::*;

proptest! {
    #[test]
    fn places_share_the_device_unless_they_are_bitmaps(bitmap in 1u32..100) {
        prop_assert!(!Place::Bitmap(bitmap).shares_device());
        prop_assert!(Place::Context.shares_device() && Place::Bound(bitmap).shares_device());
        prop_assert_eq!(Place::Bitmap(bitmap).bitmap(), Some(bitmap));
        prop_assert_eq!(Place::Context.bitmap(), None);
    }

    #[test]
    fn canvases_cover_the_target(width in 1u32..200, height in 1u32..200, smoothing in 0u32..2) {
        let mut target = Target::new(1, Place::Context, ([width, height], Format { code: 87, alpha: 1 }), [Real::from_int(96); 2]);
        target.state.smoothing = smoothing;
        let canvas = target.canvas();
        prop_assert_eq!(canvas.pixels, [width, height]);
        prop_assert_eq!(canvas.smooth, smoothing == 0);
    }
}

proptest! {
    #[test]
    fn pixel_units_ignore_the_dots(dots in 1i32..800, unit in 0u32..2) {
        let mut target = Target::new(1, Place::Context, ([8, 8], Format { code: 87, alpha: IGNORED }), [Real::from_int(dots); 2]);
        target.modes = Modes::PLAIN.measuring(unit);
        prop_assert_eq!(target.drawing_dots(), [if unit == 1 { DPI } else { Real::from_int(dots) }; 2]);
    }

    #[test]
    fn blends_change_only_fills(blend in 0u32..5) {
        let mut target = Target::new(1, Place::Context, ([8, 8], Format { code: 87, alpha: IGNORED }), [DPI; 2]);
        target.modes = Modes::PLAIN.blending(blend);
        let cleared = Step::Clear([0; 4], target.canvas().area);
        prop_assert_eq!(target.add(cleared), Ok(()));
        prop_assert_eq!(target.add(Step::PopLayer), if blend == 0 { Ok(()) } else { Err(D2d1Case::UnmeasuredModes) });
        let area = target.canvas().area;
        for (smoothing, filled) in [(1, true), (0, blend != 1 && blend != 2)] {
            target.state.smoothing = smoothing;
            let canvas = target.canvas();
            let placed = canvas.shape(&Figure::of(Outline::ellipse([4, 4, 3, 3].map(Real::from_int)))).ok().flatten();
            if let Some(placed) = placed {
                prop_assert_eq!(target.add(Step::Fill(placed, Box::new(Source::Solid([1, 2, 3, 4])))).is_ok(), filled, "{:?}", area);
            }
        }
    }

    #[test]
    fn dc_and_child_targets_change_the_usage(kind in 0u32..3, usage in 0u32..4) {
        let held = Support { kind, usage };
        prop_assert_eq!(held.dc(), Support { kind, usage: usage | 2 });
        prop_assert_eq!(held.child(false), Support { kind, usage: usage & 1 });
        prop_assert_eq!(held.child(true), Support { kind, usage: usage & 1 | 2 });
    }

    #[test]
    fn occlusion_follows_the_last_present(minimized in any::<bool>(), later in any::<bool>()) {
        let (answer, held) = Occlusion::presented(minimized).asked(later);
        prop_assert_eq!(answer, u32::from(minimized));
        prop_assert_eq!(held.asked(later).0, u32::from(minimized && later));
        prop_assert_eq!(Occlusion::default().asked(later), (0, Occlusion::Shown));
    }
}

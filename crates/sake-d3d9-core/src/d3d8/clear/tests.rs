use super::{Asked, Buried, DepthClear, Depths, Listed, STENCIL, TARGET, ZBUFFER, bury, clipped, paint, window};
use crate::d3d8::image::Shape;
use crate::d3d8::pipeline::D24S8;
use crate::d3d8::state::{Key, State};
use crate::d3d8::update::Written;
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};
use sake_raster::geom::Rect;

/// 8×8 の面の中の矩形。
fn rect([left, top, right, bottom]: [u32; 4]) -> Rect<u32> {
    Rect { left: left & 7, top: top & 7, right: right % 9, bottom: bottom % 9 }
}

fn inside(part: Rect<u32>, at: u32) -> bool {
    let (x, y) = (at & 7, at >> 3);
    part.left <= x && x < part.right && part.top <= y && y < part.bottom
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn only_surfaces_that_exist_are_cleared(flags in 0u32..16, depth in any::<Option<u32>>()) {
        let taken = Asked { flags, depth }.takes();
        if flags == 0 || flags > 7 {
            prop_assert!(!taken);
        } else {
            let depth_ok = flags & ZBUFFER == 0 || depth.is_some();
            let stencil_ok = flags & STENCIL == 0 || depth == Some(D24S8);
            prop_assert_eq!(taken, depth_ok && stencil_ok);
        }
        let always = Asked { flags: TARGET, depth }.takes();
        prop_assert!(always);
    }

    #[test]
    fn the_window_is_the_viewport_inside_the_target(view in any::<[u32; 4]>(), width in 1u32..64, height in 1u32..64) {
        let mut state = State::default();
        prop_assert!(state.put(Key::Viewport, vec![view[0] & 127, view[1] & 127, view[2] & 127, view[3] & 127, 0, 0]).is_none());
        let bounds = Rect { left: 0, top: 0, right: width, bottom: height };
        let made = window(&state, bounds);
        if !made.is_empty() {
            prop_assert!(made.right <= width && made.bottom <= height);
            prop_assert_eq!((made.left, made.top), (view[0] & 127, view[1] & 127));
        }
    }

    #[test]
    fn items_follow_each_other(base in any::<u32>(), index in any::<u32>(), size in 0u32..32) {
        let wide = u64::from(index).wrapping_mul(u64::from(size)).wrapping_add(u64::from(base));
        prop_assert_eq!(Listed { base, index, size }.address(), u32::try_from(wide).ok());
    }

    #[test]
    fn a_rect_is_cut_to_the_window(left in any::<i32>(), right in any::<i32>(), edge in 1u32..100) {
        let window = Rect { left: 0, top: 0, right: edge, bottom: edge };
        let made = clipped(Rect { left, top: -1, right, bottom: i32::MAX }, window);
        if !made.is_empty() {
            prop_assert!(made.right <= edge && made.bottom <= edge && made.top == 0);
            prop_assert_eq!(i64::from(made.left), i64::from(left).max(0));
        }
    }

    #[test]
    fn paint_fills_only_the_part(corners in any::<[u32; 4]>()) {
        let part = rect(corners);
        let shape = Shape { format: 28, usage: 0, pool: 0, samples: 0, width: 8, height: 8, depth: 1 };
        let mut pixels = vec![0u8; 64];
        prop_assert_eq!(paint(Written { pixels: &mut pixels, shape }, part, &[7]), Some(()));
        for (at, pixel) in (0u32..).zip(pixels) {
            prop_assert_eq!(pixel, if inside(part, at) { 7 } else { 0 });
        }
    }

    #[test]
    fn the_flags_pick_the_bits_that_change(flags in 0u32..8, deep in 0u32..0x100_0000, stencil in any::<u32>()) {
        let Buried { bits, word } = DepthClear { flags, deep, stencil }.buried();
        prop_assert_eq!(bits >> 8 != 0, flags & ZBUFFER != 0);
        prop_assert_eq!(bits & 0xFF != 0, flags & STENCIL != 0);
        prop_assert_eq!((word >> 8, word & 0xFF), (deep, stencil & 0xFF));
    }

    #[test]
    fn bury_changes_only_the_chosen_bits(corners in any::<[u32; 4]>(), before in vec(any::<u32>(), 64), bits in any::<u32>(), word in any::<u32>()) {
        let part = rect(corners);
        let mut pixels = before.clone();
        bury(Depths { pixels: &mut pixels, width: 8 }, &[part], Buried { bits, word });
        for ((at, after), before) in (0u32..).zip(pixels).zip(before) {
            prop_assert_eq!(after, if inside(part, at) { (before & !bits) | (word & bits) } else { before });
        }
    }
}

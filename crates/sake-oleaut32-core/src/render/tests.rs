use proptest::prelude::*;

use sake_geom::Size;

use super::{Asked, placement};

/// 境の値と小さな値が混ざる数。
fn number() -> impl Strategy<Value = i32> {
    prop_oneof![-4i32..5, Just(i32::MIN), Just(i32::MIN + 1), Just(i32::MAX), any::<i32>()]
}

/// 測った二つの形を広い整数で作った表。引数がどちらかに等しければ、その左上。
fn measured(pixels: (u32, u32), himetric: (i32, i32), args: [i32; 8]) -> Option<(i32, i32)> {
    let [x, y] = [args[0], args[1]].map(i64::from);
    let (w, h) = (i64::from(pixels.0), i64::from(pixels.1));
    let (hw, hh) = (i64::from(himetric.0), i64::from(himetric.1));
    // DIB の幅と高さは符号付きの 32 ビットの正の側。
    if w > i64::from(i32::MAX) || h > i64::from(i32::MAX) {
        return None;
    }
    let shapes = [([x, y, w, h.wrapping_neg(), 0, 0, hw, hh], (x, y.wrapping_sub(h))), ([x, y, w, h, 0, hh, hw, hh.wrapping_neg()], (x, y))];
    shapes.into_iter().find(|(shape, _)| *shape == args.map(i64::from)).and_then(|(_, (left, top))| Some((i32::try_from(left).ok()?, i32::try_from(top).ok()?)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 測った形に近い引数と、そこから一つの欄を変えた引数。
    #[test]
    fn placement_matches_the_table(
        pixels in (prop_oneof![0u32..4, Just(0x7FFF_FFFF), Just(0x8000_0000), any::<u32>()], prop_oneof![0u32..4, Just(0x7FFF_FFFF), Just(0x8000_0000), any::<u32>()]),
        himetric in (number(), number()),
        (x, y) in (number(), number()),
        flipped_source in any::<bool>(),
        change in proptest::option::of((0usize..8, number())),
    ) {
        let (w, h) = (pixels.0.cast_signed(), pixels.1.cast_signed());
        let (hw, hh) = himetric;
        let mut args = if flipped_source { [x, y, w, h, 0, hh, hw, hh.wrapping_neg()] } else { [x, y, w, h.wrapping_neg(), 0, 0, hw, hh] };
        if let Some((at, value)) = change {
            args[at] = value;
        }
        let [x, y, cx, cy, src_x, src_y, src_cx, src_cy] = args;
        let asked = Asked { x, y, cx, cy, src_x, src_y, src_cx, src_cy };
        let found = placement(Size { width: pixels.0, height: pixels.1 }, Size { width: hw, height: hh }, asked);
        prop_assert_eq!(found, measured(pixels, himetric, args));
    }
}

use proptest::prelude::*;

use super::*;
use crate::drawing::sample::{Address, Filter, Mixing};

proptest! {
    /// 掛けない色の塗りは、画素ごとの色を混ぜて書くのと同じ。
    #[test]
    fn an_opaque_texture_paints_what_the_general_path_paints(
        texels in prop::collection::vec(any::<[u8; 4]>(), 16),
        origin in prop::array::uniform2(-3.0f32..6.0),
        slope in prop::array::uniform2(-2.0f32..2.0),
        over in any::<bool>(),
        row in 0u16..4,
    ) {
        let texture = Texture { width: 4, height: 4, texels: &texels, alpha: true, address: [Address::Wrap; 2], filter: Filter::Linear, mixing: Mixing::Fine };
        let [u, v] = origin;
        let [du, dv] = slope;
        let across = Plane::new([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]], 1.0, [u, u + du, u]);
        let down = Plane::new([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]], 1.0, [v, v, v + dv]);
        let dye = Dye { tint: [255, 255, 255, 0], glow: [0, 0, 0, 255] };
        let source = Source::Texture { texture, dye, across, down, columns: Columns::of(0..0, 4, |_| None) };
        let blend = if over { Blend::Over } else { Blend::Replace };
        let opaque = source.opaque(blend, false).unwrap();
        let under = [9, 8, 7, 0];
        let mut painted = [under; 6];
        if opaque.paint(row, 0, &mut painted) {
            for (x, pixel) in (0u16..).zip(painted) {
                let [blue, green, red, _] = blended(source.at(x, row), blend, under);
                prop_assert_eq!(pixel, [blue, green, red, 0], "x={}", x);
            }
        }
        // 頂点の色を変える塗りと、アルファのある描く先は、この経路を通らない。
        prop_assert!(source.opaque(blend, true).is_none());
        prop_assert!(source.opaque(Blend::Sum, false).is_none());
    }
}

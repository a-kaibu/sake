//! 拡大と縮小の読む画素と重みの Kani の証明。

use super::{Axis, WHOLE, blend};
use sake_raster::drawing::Filter;

/// 面の中の矩形のどの写しでも、読む画素は面の中で、重みは全て以下。
#[kani::proof]
#[kani::unwind(3)]
fn d3d9_scaled_reach_stays_inside() {
    let [start, len, made, whole, index]: [u32; 5] = [kani::any(), kani::any(), 7, kani::any(), kani::any()];
    kani::assume(whole > 0 && whole <= 16_384 && start < whole && len > 0 && len <= whole - start && index < made);
    let axis = Axis { start, len, made, whole };
    for filter in [Filter::Point, Filter::Linear] {
        let reach = axis.reach(index, filter);
        assert!(reach.near < whole as usize && reach.far < whole as usize && reach.weight <= WHOLE);
    }
}

/// 混ぜた値は二つの値の間にある。
#[kani::proof]
#[kani::unwind(3)]
fn d3d9_scaled_blend_stays_between() {
    let (near, far, weight): (u8, u8, u32) = (kani::any(), kani::any(), kani::any());
    kani::assume(weight <= WHOLE);
    let made = blend(near, far, weight);
    assert!(made >= near.min(far) && made <= near.max(far));
}

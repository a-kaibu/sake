//! 端数のある描く範囲の性質。

use super::{bounds, viewport};
use proptest::prelude::{prop_assert_eq, proptest};
use sake_raster::shading::mesh::Viewport;
use sake_raster::shading::paint::Slab;

/// 描く範囲は有限の値なら端数があっても受ける。
#[test]
fn a_viewport_may_stand_between_pixels() {
    let words = [2.5f32, -3.25, 8.0, 4.5, 0.25, 0.75];
    assert_eq!(viewport(words.map(f32::to_bits)), Some(Viewport { corner: [2.5, -3.25], size: [8.0, 4.5], depths: [0.25, 0.75] }));
    for at in 0..4 {
        let mut other = words;
        other[at] = f32::NAN;
        assert_eq!(viewport(other.map(f32::to_bits)), None, "{at} 番目の語");
    }
}

proptest! {
    /// 左は丸めた端より後に中心のある画素から、右は端を切り捨てた画素の手前まで。
    #[test]
    fn a_fractional_viewport_ends_on_the_whole_pixel_below(left in 0.0f32..8.0, width in 0.0f32..8.0) {
        let view = Viewport { corner: [left, left], size: [width, width], depths: [0.0, 1.0] };
        let found = bounds(&view, None, &Slab { offset: 0, row: 64, width: 16, height: 16 });
        for at in 0..16u16 {
            let snapped = (left * 256.0).round_ties_even() / 256.0;
            let inside = f32::from(at) + 0.5 >= snapped && f32::from(at) + 1.0 <= left + width;
            prop_assert_eq!(found[0].contains(&at), inside, "{}", at);
        }
    }
}

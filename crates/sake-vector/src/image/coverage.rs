//! 不透明度のマスクに使うビットマップの透け。

use std::rc::Rc;

use super::Image;
use crate::form::{Format, PREMULTIPLIED};

/// DXGI_FORMAT_A8_UNORM と DXGI_FORMAT_B8G8R8A8_UNORM。
const A8: u32 = 65;
const BGRA: u32 = 87;

impl Image {
    /// 透けだけを引ける、青・緑・赤・透けの並びの画素。
    ///
    /// # 契約
    /// - 拒む: 掛けた透けの A8 と BGRA の他は `None`
    /// - 後: 同じ大きさで、各画素の透けが元の透け。BGRA はそのまま @test(sake_vector::image::coverage::tests::coverage_keeps_every_alpha) @test(sake::guests d2dopacity::the_default_host_matches_windows)
    #[must_use]
    pub fn coverage(&self) -> Option<Image> {
        match (self.format.code, self.format.alpha) {
            (BGRA, PREMULTIPLIED) => Some(self.clone()),
            (A8, PREMULTIPLIED) => {
                let data = self.data.iter().flat_map(|&alpha| [0, 0, 0, alpha]).collect();
                Some(Image { pixels: self.pixels, format: Format { code: BGRA, alpha: PREMULTIPLIED }, data: Rc::new(data) })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_geom::Point;

    use super::*;

    proptest! {
        /// 作った画素の透けは、元の A8 の同じ位置のバイト。
        #[test]
        fn coverage_keeps_every_alpha(alphas in prop::collection::vec(any::<u8>(), 12)) {
            let Some(mut mask) = Image::new([4, 3], Format { code: A8, alpha: PREMULTIPLIED }) else { return Err(TestCaseError::fail("too large")) };
            for (y, row) in (0..3_u32).zip(alphas.chunks(4)) {
                mask.put_row(Point { x: 0, y }, row);
            }
            let Some(covered) = mask.coverage() else { return Err(TestCaseError::fail("A8 is a mask")) };
            for (y, row) in (0..3_u32).zip(alphas.chunks(4)) {
                for (x, &alpha) in (0..4_u32).zip(row) {
                    prop_assert_eq!(covered.color(Point { x, y }), Some([0, 0, 0, alpha]));
                }
            }
        }
    }
}

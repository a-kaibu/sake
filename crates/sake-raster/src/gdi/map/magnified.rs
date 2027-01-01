//! 整数倍に拡大する写像。

use std::num::NonZeroU32;

use super::{Graphics, IDENTITY, Mapping};

impl Mapping {
    /// GM_COMPATIBLE の写像が、縦横同じ 2 以上の整数倍の拡大と平行移動だけなら、その倍率。どの論理の点も装置の画素の上に写り、CreatePen の
    /// ペンは太さを倍率倍した装置のペンと同じ画素を引く (CI の Windows の guest/penmap.golden)。
    ///
    /// # 契約
    /// - 後: `Some(k)` なら k は 2 以上で、点の差は k 倍になる @test(a_magnification_scales_every_difference)
    #[must_use]
    pub fn magnification(&self) -> Option<NonZeroU32> {
        if self.graphics != Graphics::Compatible || self.world != IDENTITY || self.effective() != self.for_points() {
            return None;
        }
        let axis = |viewport: i32, window: i32| if viewport.checked_rem(window)? == 0 { viewport.checked_div(window) } else { None };
        let (across, down) = (axis(self.for_points().0, self.window_ext.0)?, axis(self.for_points().1, self.window_ext.1)?);
        NonZeroU32::new(u32::try_from(across).ok()?).filter(|times| across == down && times.get() > 1)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::super::{Bits, Mapping, Mode, Side};
    use crate::geom::Size;

    /// 画面の大きさ。
    const SCREEN: Size<i32> = Size { width: 1024, height: 768 };

    proptest! {
        /// 整数倍の拡大と答える写像では、二つの点の差が倍率倍になる。
        #[test]
        fn a_magnification_scales_every_difference(first in [-1000..1000, -1000..1000], second in [-1000..1000, -1000..1000], extent in 1..50, across in -6..7, down in -6..7) {
            let mut map = Mapping::INITIAL;
            map.set_mode(Mode::Anisotropic, SCREEN);
            let window = map.set_extent(Side::Window, Size { width: extent, height: extent }).is_ok();
            prop_assert!(window);
            let viewport = Size { width: extent.saturating_mul(across), height: extent.saturating_mul(down) };
            let put = map.set_extent(Side::Viewport, viewport).is_ok();
            let taken = put && across == down && across > 1;
            prop_assert_eq!(map.magnification().is_some(), taken);
            if let Some(times) = map.magnification() {
                let (a, b) = (map.to_device(first.into(), Bits::Narrow), map.to_device(second.into(), Bits::Narrow));
                let times = i64::from(times.get());
                let apart = |from: i32, to: i32| i64::from(from).wrapping_sub(i64::from(to));
                prop_assert_eq!(apart(a.x, b.x), apart(first[0], second[0]).wrapping_mul(times));
                prop_assert_eq!(apart(a.y, b.y), apart(first[1], second[1]).wrapping_mul(times));
            }
        }
    }
}

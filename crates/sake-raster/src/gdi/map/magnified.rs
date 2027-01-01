//! 整数倍に拡大する写像。

use std::num::NonZeroU32;

use super::{Graphics, IDENTITY, Mapping};
use crate::gdi::wide::Diameter;

/// 伸縮する写像の下の CreatePen のペンの、装置の上の先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tip {
    /// この太さ (画素) の円のペンと同じ。
    Width(u32),
    /// 直径が縦横で違うか、画素の整数でない楕円。
    Oval(Diameter),
}

/// 表のペンで引く直径の限り (6.5 画素)。
const TABLE_BELOW: u32 = 104;
/// 表のペンと折れ線の円の間で測っていない直径の限り (7 画素)。
const ROUND_FROM: u32 = 112;

/// 論理の太さ `width` を、窓の伸幅 `window` からビューポートの伸幅 `viewport` へ写した直径 (1/16 画素)。真ん中は測っていない。
fn diameter(width: u32, (viewport, window): (i32, i32)) -> Option<u32> {
    let size = u128::from(width).checked_mul(16)?.checked_mul(u128::from(viewport.unsigned_abs()))?;
    let window = u128::from(window.unsigned_abs());
    let rest = size.checked_rem(window)?;
    let whole = size.checked_div(window)?;
    let doubled = rest.checked_mul(2)?;
    if doubled == window {
        return None;
    }
    u32::try_from(whole.checked_add(u128::from(doubled > window))?).ok()
}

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

    /// GM_COMPATIBLE で世界の変換の無い伸縮の写像の下の、CreatePen の太さ `width` のペンの先 (CI の Windows の guest/scalepen.golden)。
    /// 縦横の直径が同じで 6.5 画素より細ければ画素に丸めた太さのペン、ほかは直径を 1/16 画素に丸めた円か楕円。測っていない
    /// 大きさ (丸めの真ん中、6.5 画素から 7 画素) は `None`。
    ///
    /// # 契約
    /// - 後: 整数倍の拡大なら [`Tip::Width`] は太さの倍率倍 @test(a_magnified_tip_is_the_multiplied_width)
    #[must_use]
    pub fn pen_tip(&self, width: u32) -> Option<Tip> {
        if self.graphics != Graphics::Compatible || self.world != IDENTITY || self.effective() != self.for_points() {
            return None;
        }
        let (viewport_across, viewport_down) = self.for_points();
        let across = diameter(width, (viewport_across, self.window_ext.0))?;
        let down = diameter(width, (viewport_down, self.window_ext.1))?;
        if across != down {
            return Some(Tip::Oval(Diameter { across, down }));
        }
        if across < TABLE_BELOW {
            let pixels = across.checked_add(8)?.checked_div(16)?.max(1);
            return Some(Tip::Width(pixels));
        }
        if across < ROUND_FROM {
            return None;
        }
        match across.checked_rem(16)? {
            0 => Some(Tip::Width(across.checked_div(16)?)),
            _ => Some(Tip::Oval(Diameter { across, down })),
        }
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

//! 太い PS_INSIDEFRAME のペンで引く丸い図形の箱 (guest/insideell.golden)。

use super::{ArcBox, Boxing, Frame, Turn};
use crate::gdi::wide::Diameter;

impl Frame {
    /// 直径 `pen` (1/16 画素) の PS_INSIDEFRAME のペンで引く図形の箱: 画素の箱の左右の端から横の直径の半分、上下の端から縦の直径の
    /// 半分だけ内の 28.4 の両端を、ペンの中心線が通る。角度と角の比を測る論理の矩形は変わらない。
    ///
    /// # 契約
    /// - 拒む: 画素の箱でない図形の箱と、28.4 で 32 ビットに入らない端と、ペンより小さい箱は `None`。ペンより小さい箱を Windows は
    ///   ペンより細く描き、その形の規則は分かっていない (docs/measured/gdi32.md)
    /// - 後: ペンの中心線の両端は、画素の端から直径の半分だけ内 @test(the_inside_frame_is_half_a_pen_within)
    #[must_use]
    pub fn inside(&self, pen: Diameter) -> Option<Frame> {
        let Boxing::Pixels(area, _, turn) = self.boxing else { return None };
        let end = |pixel: i64, half: i64| i32::try_from(pixel.checked_mul(16)?.checked_add(half)?).ok();
        let across = i64::from(pen.across / 2);
        let down = i64::from(pen.down / 2);
        let ends = [end(area.left, across)?, end(area.top, down)?, end(area.right, across.checked_neg()?)?, end(area.bottom, down.checked_neg()?)?];
        let [left, top, right, bottom] = ends.map(i64::from);
        if left > right || top > bottom {
            return None;
        }
        let (above, below) = match turn {
            Turn::Counterclockwise => (top, bottom),
            Turn::Clockwise => (bottom, top),
        };
        let oval = ArcBox::around([left, above, right, below]);
        Some(Frame { rect: self.rect, edges: oval, oval, boxing: Boxing::Inside(ends, turn) })
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Boxing, Diameter, Frame, Turn};
    use crate::gdi::arc::Reach;
    use crate::gdi::region::Area;

    proptest! {
        #[test]
        fn the_inside_frame_is_half_a_pen_within(left in -500i64..500, top in -500i64..500, width in 1i64..500, height in 1i64..500, across in 0u32..256, down in 0u32..256) {
            let area = Area { left, top, right: left.wrapping_add(width), bottom: top.wrapping_add(height) };
            let frame = Frame::of_pixels(area, Reach::Framed, Turn::Counterclockwise).unwrap();
            let (x, y) = (i64::from(across / 2), i64::from(down / 2));
            let ends = [left.wrapping_mul(16).wrapping_add(x), top.wrapping_mul(16).wrapping_add(y), left.wrapping_add(width).wrapping_mul(16).wrapping_sub(x), top.wrapping_add(height).wrapping_mul(16).wrapping_sub(y)];
            let found = frame.inside(Diameter { across, down });
            if ends[0] > ends[2] || ends[1] > ends[3] {
                prop_assert_eq!(found, None);
            } else {
                let ends = ends.map(|end| i32::try_from(end).unwrap());
                prop_assert_eq!(found.map(|found| found.boxing), Some(Boxing::Inside(ends, Turn::Counterclockwise)));
                prop_assert_eq!(found.and_then(|found| found.inside(Diameter { across, down })), None);
            }
        }
    }
}

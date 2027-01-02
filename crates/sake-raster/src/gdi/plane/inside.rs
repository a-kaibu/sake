//! 太い PS_INSIDEFRAME のペンで引く図形の箱 (guest/insideell.golden・guest/insidepath.golden)。

use super::{ArcBox, Boxing, Frame, Turn};
use crate::gdi::wide::Diameter;

impl Frame {
    /// 直径 `pen` (1/16 画素) の PS_INSIDEFRAME のペンで引く図形の箱: 画素の箱の上下の端から縦の直径の半分 (反時計回りなら
    /// 切り上げ、時計回りなら切り捨て) だけ内で、左右の端からは横の直径の半分だけ内。奇数の横の直径は、先の行 (反時計回りなら上、時計回りなら下) では左が切り上げ・右が
    /// 切り捨て、後の行ではその逆で、箱は 1/16 画素だけ傾いた平行四辺形になる。角度と角の比を測る論理の矩形は変わらない。
    ///
    /// # 契約
    /// - 拒む: 画素の箱でない図形の箱と、28.4 で 32 ビットに入らない端と、ペンより小さい箱は `None`。ペンより小さい箱を Windows は
    ///   ペンより細く描き、その形の規則は分かっていない (docs/measured/gdi32.md)
    /// - 後: 角は画素の端から直径の半分だけ内 @test(the_inside_frame_is_half_a_pen_within) @test(sake::guests insidepath::the_default_host_matches_windows)
    #[must_use]
    pub fn inside(&self, pen: Diameter) -> Option<Frame> {
        let Boxing::Pixels(area, _, turn) = self.boxing else { return None };
        let end = |pixel: i64, by: i64| pixel.checked_mul(16)?.checked_add(by).filter(|at| i32::try_from(*at).is_ok());
        let (least, most) = (i64::from(pen.across / 2), i64::from(pen.across.div_ceil(2)));
        let down = i64::from(match turn {
            Turn::Counterclockwise => pen.down.div_ceil(2),
            Turn::Clockwise => pen.down / 2,
        });
        let (top, bottom) = (end(area.top, down)?, end(area.bottom, down.checked_neg()?)?);
        let (near_left, near_right) = (end(area.left, most)?, end(area.right, least.checked_neg()?)?);
        let (far_left, far_right) = (end(area.left, least)?, end(area.right, most.checked_neg()?)?);
        if near_left > far_right || top > bottom {
            return None;
        }
        let (first, second) = match turn {
            Turn::Counterclockwise => (top, bottom),
            Turn::Clockwise => (bottom, top),
        };
        let oval = ArcBox::spanned((near_right, first), (near_left, first), (far_left, second));
        Some(Frame { rect: self.rect, edges: oval, oval, boxing: Boxing::Mapped })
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
            let found = frame.inside(Diameter { across, down });
            let fits = i64::from(across.div_ceil(2)).wrapping_mul(2) <= width.wrapping_mul(16) && i64::from(down.div_ceil(2)).wrapping_mul(2) <= height.wrapping_mul(16);
            prop_assert_eq!(found.is_some(), fits);
            if let Some(found) = found {
                let (one, other, y) = (i64::from(across.div_ceil(2)), i64::from(across / 2), i64::from(down.div_ceil(2)));
                let (l, t, r, b) = (left.wrapping_mul(16), top.wrapping_mul(16), left.wrapping_add(width).wrapping_mul(16), top.wrapping_add(height).wrapping_mul(16));
                prop_assert_eq!(found.edges.a, (r.wrapping_sub(other), t.wrapping_add(y)));
                prop_assert_eq!(found.edges.b, (l.wrapping_add(one), t.wrapping_add(y)));
                prop_assert_eq!(found.edges.c, (l.wrapping_add(other), b.wrapping_sub(y)));
                prop_assert_eq!(found.edges.d, (r.wrapping_sub(one), b.wrapping_sub(y)));
                prop_assert_eq!(found.inside(Diameter { across, down }), None);
            }
        }
    }
}

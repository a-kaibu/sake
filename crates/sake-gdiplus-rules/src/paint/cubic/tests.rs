use crate::paint::turned::Spot;
use proptest::prelude::*;
use sake_geom::Point;

use super::*;

proptest! {
    #[test]
    fn whole_positions_take_their_pixel(column in 0i64..100, row in 0i64..100) {
        let color = |at: Source| Ok::<u32, ()>(0xff00_0000 | u32::try_from(at.column.rem_euclid(256).saturating_add(at.row.rem_euclid(256).saturating_mul(256))).unwrap_or_default());
        prop_assert_eq!(sampled(Spot { across: column.saturating_mul(ONE), down: row.saturating_mul(ONE) }, color), color(Source { column, row }));
    }

    /// 位相 0 は、どんな画素でも二つ目の画素だけを取る (色が不透明度以下の時)。
    #[test]
    fn phase_zero_takes_the_second_pixel(first: u32, third: u32, fourth: u32, alpha: u8, shade: u8) {
        let value = shade.min(alpha);
        let second = u32::from_le_bytes([value, value, value, alpha]);
        prop_assert_eq!(blend([first, second, third, fourth], 0), second);
    }

    /// 元の絵と同じ大きさの描く先は、画素をそのまま写す。
    #[test]
    fn an_unscaled_picture_is_copied(width in 1u32..6, height in 1u32..6, x in 0u32..6, y in 0u32..6) {
        let dest = Boxed { x: 0, y: 0, width: width.cast_signed(), height: height.cast_signed() };
        let cubic = Cubic { dest, source: Size { width, height } };
        let shade = |at: Source| {
            let inside = (0..i64::from(width)).contains(&at.column) && (0..i64::from(height)).contains(&at.row);
            let [value, ..] = at.column.saturating_mul(7).saturating_add(at.row.saturating_mul(3)).to_le_bytes();
            Ok::<u32, ()>(if inside { u32::from_le_bytes([value, value, value, 255]) } else { 0 })
        };
        let drawn = cubic.row(Point { x: 0, y }).map(|row| row.color(x, shade));
        if x < width && y < height {
            prop_assert_eq!(drawn, Some(shade(Source { column: i64::from(x), row: i64::from(y) })));
        }
    }
}

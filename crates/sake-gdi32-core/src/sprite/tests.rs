//! 絵を地に重ねる計算の性質。列は一列ずつ並べた絵と、混ぜる値は広い整数の割り算と比べる。

use super::{Heights, Layers, Picture, SIDE, Sliced, Sprite, faded, over, stretched};
use proptest::prelude::*;
use sake_raster::gdi::region::Area;
use sake_raster::geom::{Point, Size};

/// 列の番号を青に入れた、高さ 2 の絵。
fn numbered(width: usize) -> Picture {
    let pixels: Vec<u32> = (0..2).flat_map(|_| (0..width).map(|at| u32::try_from(at).unwrap())).collect();
    Picture { pixels: Box::leak(pixels.into_boxed_slice()), width }
}

/// `size` 列の縁を `drawn` 列に縮めた並び: 各列の真ん中が入る縁の列。
fn shrunk(size: i64, drawn: i64) -> Vec<i64> {
    (0..drawn).map(|x| (0..size).rev().find(|at| at.saturating_mul(drawn).saturating_mul(2) <= x.saturating_mul(2).saturating_add(1).saturating_mul(size)).unwrap()).collect()
}

/// 幅 `width` に描いたときの絵の列の並び。
fn columns(left: i64, right: i64, width: i64) -> Vec<i64> {
    let sides = left.saturating_add(right);
    if width >= sides {
        let between = std::iter::repeat_n(left, usize::try_from(width.saturating_sub(sides)).unwrap());
        let after = (0..right).map(|at| left.saturating_add(1).saturating_add(at));
        return (0..left).chain(between).chain(after).collect();
    }
    let narrow = width.saturating_mul(left).div_euclid(sides);
    let after = shrunk(right, width.saturating_sub(narrow)).into_iter().map(|at| left.saturating_add(1).saturating_add(at));
    shrunk(left, narrow).into_iter().chain(after).collect()
}

/// 成分に割合を掛けて 255 で割った最も近い数。
fn scaled(value: u8, share: u8) -> u32 {
    u32::from(value).saturating_mul(u32::from(share)).saturating_add(127).div_euclid(255)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 絵の画素は、矩形の左上から数えた列と行のもの。外は無い。
    #[test]
    fn a_picture_is_read_from_the_corner_of_its_area(on in (0u32..40, 0u32..40), corner in (-10i64..30, -10i64..30)) {
        static SPRITE: Sprite = {
            let mut rows = [[0; SIDE]; SIDE];
            let mut at = 0;
            while at < SIDE * SIDE {
                rows[at / SIDE][at % SIDE] = u32::from_le_bytes([(at % SIDE).to_le_bytes()[0], (at / SIDE).to_le_bytes()[0], 0, 0]);
                at += 1;
            }
            rows
        };
        let picture = Picture::square(&SPRITE);
        prop_assert_eq!(picture.size(), Some((13, 13)));
        let area = Area::at(Point { x: corner.0, y: corner.1 }, Size { width: 13, height: 13 });
        let (x, y) = (i64::from(on.0).saturating_sub(corner.0), i64::from(on.1).saturating_sub(corner.1));
        let inside = (0..13).contains(&x) && (0..13).contains(&y);
        let expected = inside.then(|| u32::from_le_bytes([x.to_le_bytes()[0], y.to_le_bytes()[0], 0, 0]));
        prop_assert_eq!(picture.under(area, Point { x: on.0, y: on.1 }), expected);
        prop_assert_eq!(picture.at(x, y), expected);
    }

    /// 伸び縮みさせた行は絵の中で、下へ行くほど戻らず、同じ高さならそのまま。
    #[test]
    fn stretched_rows_stay_inside_the_picture(from in 1i64..40, to in 1i64..40, y in -5i64..45) {
        let row = stretched(y, Heights { from, to });
        prop_assert_eq!(row.is_some(), (0..to).contains(&y));
        if let Some(row) = row {
            prop_assert!((0..from).contains(&row));
            let below = stretched(y.saturating_add(1), Heights { from, to });
            prop_assert!(below.is_none_or(|next| next >= row));
            prop_assert_eq!(stretched(y, Heights { from: to, to }), Some(y));
        }
    }

    /// 幅を合わせた絵は、縁を残して間の一列を繰り返し、狭ければ縁を縮める。
    #[test]
    fn a_sliced_picture_keeps_its_sides(left in 1i64..25, right in 1i64..25, width in 0i64..80, x in 0u32..90) {
        let picture = numbered(usize::try_from(left.saturating_add(right).saturating_add(1)).unwrap());
        let sliced = Sliced { picture, sides: (left, right), share: 255 };
        let area = Area::at(Point { x: 0, y: 0 }, Size { width, height: 2 });
        let expected = columns(left, right, width).get(usize::try_from(x).unwrap()).map(|&at| u32::try_from(at).unwrap());
        prop_assert_eq!(sliced.under(area, Point { x, y: 1 }), expected);
        prop_assert_eq!(sliced.under(area, Point { x, y: 2 }), None);
    }

    /// 重ねた画素は、成分ごとに、絵の値に地 × (255 - 不透明度) / 255 を足して 255 で止めた値。薄めた画素は成分ごとに割合を掛けた値。
    #[test]
    fn pixels_mix_like_wide_division(source in any::<[u8; 4]>(), ground in any::<[u8; 4]>(), share in any::<u8>()) {
        let [.., alpha] = source;
        let laid = over(Layers { source: u32::from_le_bytes(source), ground: u32::from_le_bytes(ground) }).to_le_bytes();
        for ((mixed, from), under) in laid.into_iter().zip(source).zip(ground) {
            prop_assert_eq!(u32::from(mixed), u32::from(from).saturating_add(scaled(under, 255u8.saturating_sub(alpha))).min(255));
        }
        let thinned = faded(u32::from_le_bytes(source), share).to_le_bytes();
        for (value, from) in thinned.into_iter().zip(source) {
            prop_assert_eq!(u32::from(value), scaled(from, share));
        }
    }
}

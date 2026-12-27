//! 画素の並びの写しの性質。

use sake_geom::Point;
use proptest::prelude::*;

use super::{Area, Format, Image};

/// 透けを持つ 4 バイトの形式。
fn format() -> Format {
    Format { code: 87, alpha: 1 }
}

/// 一行のバイトの並びから作った、幅と高さが `pixels` の画素。
fn filled(pixels: [u32; 2], seed: u8) -> Option<Image> {
    let mut image = Image::new(pixels, format())?;
    let [width, height] = pixels;
    for y in 0..height {
        let bytes: Vec<u8> = (0..width.saturating_mul(4)).map(|at| seed.wrapping_add(at.to_le_bytes()[0]).wrapping_add(y.to_le_bytes()[0])).collect();
        image.put_row(Point { x: 0, y }, &bytes);
    }
    Some(image)
}

proptest! {
    #[test]
    fn a_crop_of_the_whole_is_the_same(width in 0..6_u32, height in 0..6_u32, seed in any::<u8>()) {
        let Some(image) = filled([width, height], seed) else { return Err(TestCaseError::fail("too large")) };
        let copy = image.crop(Area::whole([width, height].into()));
        for y in 0..height {
            prop_assert_eq!(copy.row(Point { x: 0, y }, width), image.row(Point { x: 0, y }, width));
        }
    }

    #[test]
    fn copying_writes_only_where_both_have_pixels(x in 0..8_u32, y in 0..8_u32, seed in any::<u8>()) {
        let (Some(mut to), Some(from)) = (filled([4, 4], seed), filled([2, 2], seed.wrapping_add(100))) else { return Err(TestCaseError::fail("too large")) };
        let before = to.crop(Area::whole([4, 4].into()));
        to.copy([x, y].into(), &from, Area::whole([2, 2].into()));
        for row in 0..4_u32 {
            for column in 0..4_u32 {
                let source = column.checked_sub(x).zip(row.checked_sub(y)).filter(|&(across, down)| across < 2 && down < 2);
                let expected = match source {
                    Some((across, down)) => from.row(Point { x: across, y: down }, 1),
                    None => before.row(Point { x: column, y: row }, 1),
                };
                prop_assert_eq!(to.row(Point { x: column, y: row }, 1), expected);
            }
        }
    }

    #[test]
    fn a_partial_pixel_is_not_written(x in 0..4_u32, length in 1..4_usize) {
        let Some(mut image) = filled([4, 1], 1) else { return Err(TestCaseError::fail("too large")) };
        let before = image.crop(Area::whole([4, 1].into()));
        image.put_row(Point { x, y: 0 }, &vec![0xEE; length]);
        prop_assert_eq!(image.row(Point { x: 0, y: 0 }, 4), before.row(Point { x: 0, y: 0 }, 4));
    }
}

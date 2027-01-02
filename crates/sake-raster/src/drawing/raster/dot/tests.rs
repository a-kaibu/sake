//! 点の画素を、実機の記録 (guest/d3d9dots.golden) と比べる。

use proptest::prelude::*;

use super::Dot;
use crate::drawing::raster::recorded::words;
use crate::geom::{Rect, Size};

/// guest/d3d9dots.c の描く先の大きさ。
const SIZE: Size<u16> = Size { width: 32, height: 16 };

/// 大きさを上限で止めない場面の上限と、下限の初めの値。
const RANGE: [f32; 2] = [1.0, 256.0];

/// 記録の場面 `number` の画素。
fn measured(number: usize) -> Vec<u32> {
    let golden = include_str!("../../../../../../guest/d3d9dots.golden");
    let mut lines = golden.lines().skip_while(|line| *line != format!("case=0x{number:08x}"));
    words(lines.find(|line| line.starts_with(" pixels=")).unwrap())
}

/// 覆う矩形の画素の (y << 16 | x)。
fn places(covered: Option<Rect<u32>>) -> Vec<u32> {
    let Some(Rect { left, top, right, bottom }) = covered else { return Vec::new() };
    (top..bottom).flat_map(|y| (left..right).map(move |x| y << 16 | x)).collect()
}

#[test]
fn the_drawn_pixels_are_the_measured_ones() {
    let across = [-2.0, -1.25, -1.0, -0.75, -0.5, -0.4, -0.25, 0.0, 10.25, 10.5, 10.75, 31.0, 31.25, 31.5, 31.75, 32.0, 32.5, 33.0];
    let down = [-1.0, -0.5, -0.25, 15.25, 15.5, 16.0];
    let centers: Vec<[f32; 2]> = across.map(|x| [x, 8.0]).into_iter().chain(down.map(|y| [8.0, y])).chain([[-0.4, -0.4]]).collect();
    let sizes: [f32; 5] = [0.5, 1.0, 1.25, 2.0, 3.0];
    let grid = sizes.iter().flat_map(|size| centers.iter().map(move |center| (*size, RANGE, *center)));
    for (number, (size, range, center)) in grid.enumerate() {
        assert_eq!(places(Dot::new(size, range).unwrap().covers(center, SIZE)), measured(number), "{size} {center:?}");
    }
}

/// 大きさの限りの場面 (番号は 200 から)。
#[test]
fn bounded_sizes_are_the_measured_ones() {
    let near_one = [1.007_812_5, 1.125].into_iter().flat_map(|size| [(size, RANGE, [-0.4, 8.0]), (size, RANGE, [8.0, -0.25]), (size, RANGE, [10.5, 8.0])]);
    let large = [7.5, 64.0, 100.0].into_iter().flat_map(|size| [10.25, -3.0, 45.0].map(|x| (size, RANGE, [x, 8.0])));
    let clamped = [
        (1.0, [3.0, 256.0], [-0.4, 8.0]),
        (1.0, [3.0, 256.0], [10.25, 8.0]),
        (0.25, [0.0, 256.0], [10.25, 8.0]),
        (0.25, [0.0, 256.0], [-0.4, 8.0]),
        (0.0, [0.0, 256.0], [10.25, 8.0]),
        (5.0, [1.0, 2.0], [10.25, 8.0]),
    ];
    for (number, (size, range, center)) in (200..).zip(near_one.chain(large).chain(clamped)) {
        assert_eq!(places(Dot::new(size, range).unwrap().covers(center, SIZE)), measured(number), "{number}");
    }
}

#[test]
fn unmeasured_sizes_are_refused() {
    assert_eq!(Dot::new(f32::NAN, RANGE), None);
    assert_eq!(Dot::new(1.0, [2.0, 1.0]), None);
}

proptest! {
    /// 覆う画素は面の中で、中心から大きさの半分と 1 画素の内。
    #[test]
    fn dots_stay_inside_and_near(x in -50.0f32..80.0, y in -50.0f32..60.0, size in 0.0f32..40.0) {
        let half = size.max(1.0) / 2.0 + 1.0;
        if let Some(Rect { left, top, right, bottom }) = Dot::new(size, [0.0, 64.0]).unwrap().covers([x, y], SIZE) {
            prop_assert!(left < right && top < bottom && right <= u32::from(SIZE.width) && bottom <= u32::from(SIZE.height));
            let near = |low: u32, high: u32, at: f32| {
                let [low, high] = [low, high].map(|edge| f32::from(u16::try_from(edge).unwrap()));
                low >= at - half && high <= at + half + 1.0
            };
            prop_assert!(near(left, right, x) && near(top, bottom, y));
        }
    }
}

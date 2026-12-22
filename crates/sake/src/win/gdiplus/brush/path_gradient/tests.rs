//! 道のグラデーションの長方形と中心の規則を Windows 実機の格子 (guest/gdippgrad.golden) と照らす。

use super::rules::PathGradient;
use crate::win::gdiplus::objects::Point;
use crate::win::gdiplus::real::Real;

const GOLDEN: &str = include_str!("../../../../../../../guest/gdippgrad.golden");

#[test]
fn the_path_gradient_shapes_match_the_windows_grid() {
    let mut rows = 0;
    for line in GOLDEN.lines() {
        let Some((args, answer)) = line.strip_prefix("points ").and_then(|line| line.split_once('=')) else { continue };
        let words: Vec<u32> = args.split_whitespace().map(|word| u32::from_str_radix(word, 16).unwrap()).collect();
        let (count, wrap, coordinates) = (words[0], words[1], &words[2..]);
        if count.cast_signed() < 0 {
            continue;
        }
        let points: Vec<Point> = coordinates.as_chunks::<2>().0.iter().map(|pair| Point { x: Real::from_bits(pair[0]), y: Real::from_bits(pair[1]) }).collect();
        match PathGradient::around(&points, (0, wrap)) {
            Some(brush) => {
                let hex = |values: &[Real]| values.iter().fold(String::new(), |text, value| format!("{text} {:08x}", value.bits()));
                let want = format!("0 r0:{} p0:{} n0:{count:08x}", hex(&brush.rect), hex(&[brush.center.x, brush.center.y]));
                assert!(answer.starts_with(&want), "{line}\n{want}");
            }
            None => assert_eq!(answer, "3 null", "{line}"),
        }
        rows += 1;
    }
    assert!(rows > 450, "{rows}");
}

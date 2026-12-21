use super::{Shared, run};
use crate::win::user32::Hwnd;

/// 点ごとの定義で作った親の面と子の写しが、行の切れでまとめて写したものと、はみ出しと負の位置も含めて一致する。
#[test]
fn a_child_row_maps_pixel_by_pixel() {
    for root_size in [(1i64, 1i64), (4, 3), (6, 5)] {
        for size in [(1i64, 1i64), (3, 2), (7, 6)] {
            for across in -8..8i64 {
                for down in -7..7i64 {
                    let shared = Shared { root: Hwnd(2), offset: (across, down), size, root_size };
                    let pixel = |value: i64| u32::try_from(value).unwrap_or(0).to_le_bytes();
                    let inside = |x: i64, y: i64, (width, height): (i64, i64)| x >= 0 && y >= 0 && x < width && y < height;
                    let mut surface: Vec<u8> = (0..root_size.0 * root_size.1).flat_map(|at| pixel(at + 1)).collect();
                    let lifted: Vec<u8> = (0..size.1).flat_map(|y| (0..size.0).map(move |x| (x, y))).flat_map(|(x, y)| {
                        let (rx, ry) = (across + x, down + y);
                        pixel(if inside(rx, ry, root_size) { ry * root_size.0 + rx + 1 } else { 0 })
                    }).collect();
                    assert_eq!(shared.lift(&surface), lifted);
                    let drawn: Vec<u8> = (0..size.0 * size.1).flat_map(|at| pixel(at + 1000)).collect();
                    let expected: Vec<u8> = (0..root_size.1).flat_map(|y| (0..root_size.0).map(move |x| (x, y))).flat_map(|(x, y)| {
                        let (cx, cy) = (x - across, y - down);
                        pixel(if inside(cx, cy, size) { cy * size.0 + cx + 1000 } else { y * root_size.0 + x + 1 })
                    }).collect();
                    shared.lower(&mut surface, &drawn);
                    assert_eq!(surface, expected);
                }
            }
        }
    }
}

/// 子か親の外の行と、横に重ならない子は一切れも無い。
#[test]
fn rows_outside_either_surface_are_refused() {
    assert_eq!(run((4, 4), (0, 0), (4, 4), 4), None);
    assert_eq!(run((4, 4), (0, 0), (4, 4), -1), None);
    assert_eq!(run((4, 4), (0, -2), (4, 4), 1), None);
    assert_eq!(run((4, 4), (4, 0), (4, 4), 0), None);
    assert_eq!(run((4, 4), (-4, 0), (4, 4), 0), None);
}

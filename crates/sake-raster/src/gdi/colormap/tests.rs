use crate::color::Rgb;
use super::Colormap;

/// 色の立方体の 27 ます (各色 0・16・31) の番号。赤が上の桁。
fn corners(map: &Colormap, levels: &[u8]) -> Vec<Option<u8>> {
    let mut found = Vec::new();
    for &red in levels {
        for &green in levels {
            found.extend(levels.iter().map(|&blue| map.get(Rgb { red, green, blue })));
        }
    }
    found
}

#[test]
fn black_and_white_leave_one_corner_unwritten() {
    let map = Colormap::new(&[[0, 0, 0], [255, 255, 255]]);
    assert_eq!(corners(&map, &[0, 31]), [Some(0), Some(0), Some(0), None, Some(0), Some(0), Some(1), Some(1)]);
}

#[test]
fn the_sixteen_system_colours_match_windows() {
    let (half, full, gray) = (0x80, 0xFF, 0xC0);
    let palette = [
        [0, 0, 0], [half, 0, 0], [0, half, 0], [half, half, 0], [0, 0, half], [half, 0, half], [0, half, half], [gray, gray, gray],
        [half, half, half], [full, 0, 0], [0, full, 0], [full, full, 0], [0, 0, full], [full, 0, full], [0, full, full], [full, full, full],
    ];
    let expected = [
        Some(0), Some(4), Some(12), Some(2), Some(6), Some(6), Some(10), Some(14), Some(14),
        Some(1), Some(5), Some(13), Some(3), Some(8), Some(8), Some(3), None, None,
        Some(9), Some(13), Some(13), Some(11), Some(7), None, Some(11), Some(15), Some(15),
    ];
    assert_eq!(corners(&Colormap::new(&palette), &[0, 16, 31]), expected);
}

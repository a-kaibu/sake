//! 命令を実行した輪郭を、独立した読み手 (FreeType 2.13 の白黒の描画の向き) と比べる。

use super::outline;
use crate::win::gdi32::text::cleartype::scan::Point;
use sake_testkit::machine_fonts;

/// 輪郭の一回りを、続く同じ点を除いて最も小さい並びから始めた点の列にする (始める点は読み手ごとに違う)。
fn canonical(contour: &[Point]) -> Vec<(i64, i64, bool)> {
    let all: Vec<(i64, i64, bool)> = contour.iter().map(|point| (point.x, point.y, point.on)).collect();
    let mut kept: Vec<(i64, i64, bool)> = Vec::new();
    for point in &all {
        if kept.last() != Some(point) {
            kept.push(*point);
        }
    }
    while kept.len() > 1 && kept.first() == kept.last() {
        kept.pop();
    }
    (0..kept.len()).map(|start| [&kept[start..], &kept[..start]].concat()).min().unwrap_or_default()
}

/// MS PGothic の 37 番おきのグリフの 24 画素の輪郭の点の FNV-1a が、freetype-py (FT_LOAD_TARGET_MONO) の点を 1/128 画素にして、
/// 続く制御点の真ん中の点を足したものと同じこと (一点だけの輪郭は除く)。
#[test]
fn the_hinted_outline_is_that_of_freetype() {
    let fonts = machine_fonts().unwrap();
    let (_, bytes) = fonts.iter().find(|(name, _)| *name == "msgothic.ttc").unwrap();
    let mut hash = 0x811c_9dc5u32;
    let mut points = 0;
    for glyph in (1..22289).step_by(37) {
        for contour in outline(bytes, 2, glyph, 24).unwrap().iter().filter(|contour| contour.len() > 1) {
            for (x, y, on) in canonical(contour) {
                points += 1;
                for value in [x, y, i64::from(on)] {
                    for byte in i32::try_from(value).unwrap().to_le_bytes() {
                        hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
                    }
                }
            }
        }
    }
    assert_eq!((points, hash), (38012, 0x617e_e724));
    // 面の番号も、面に無いグリフの番号も、読めないファイルも断る。
    assert_eq!(outline(bytes, 3, 1, 24), None);
    assert_eq!(outline(bytes, 2, u16::MAX, 24), None);
    assert_eq!(outline(b"not a font", 0, 1, 24), None);
}

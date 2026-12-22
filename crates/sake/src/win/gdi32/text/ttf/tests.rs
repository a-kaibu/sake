//! グリフの輪郭の読み方。

use super::{instructions, outline};

/// 一つの輪郭で四つの点のグリフ。座標の差の四つの書き方 (前と同じ・16 ビット・負の 1 バイト・正の 1 バイト) を全て使い、
/// 二つ目の点は曲線の外の制御点。命令は一つ (0x20)。
const GLYPH: [u8; 24] = [0, 1, 0, 0, 0, 0, 1, 44, 0, 10, 0, 3, 0, 1, 0x20, 0x31, 0x20, 0x27, 0x15, 1, 44, 10, 10, 10];

#[test]
fn the_packed_coordinates_are_decoded() {
    let (bbox, contours) = outline(&GLYPH).unwrap();
    assert_eq!(bbox, (0, 0, 300, 10));
    let points: Vec<Vec<(i16, i16, bool)>> = contours.iter().map(|contour| contour.iter().map(|point| (point.x, point.y, point.on)).collect()).collect();
    assert_eq!(points, [[(0, 0, true), (300, 0, false), (290, 10, true), (290, 0, true)]]);
    assert_eq!(instructions(&GLYPH), Some([0x20].as_slice()));
    // 途中で切れたグリフと複合のグリフは読まない。
    assert!((0..GLYPH.len()).all(|len| outline(GLYPH.get(..len).unwrap()).is_none()));
    assert!(outline(&[0xFF; 24]).is_none());
}

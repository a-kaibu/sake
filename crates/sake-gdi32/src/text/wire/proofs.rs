//! 寸法の構造体のバイトの並びの証明。

use super::glyphmetrics_bytes;

/// 任意の 32 ビットの大きさ・32 ビットの原点・16 ビットの進みで、GLYPHMETRICS の 20 バイトの欄がその値で、gmCellIncY が 0 であること。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_glyphmetrics_bytes() {
    let (width, height, x, y, advance): (u32, u32, i32, i32, i16) = (kani::any(), kani::any(), kani::any(), kani::any(), kani::any());
    let bytes = glyphmetrics_bytes((i64::from(width), i64::from(height)), (i64::from(x), i64::from(y)), i64::from(advance)).unwrap();
    assert_eq!(bytes.len(), 20);
    let word = |at: usize| i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    assert!(word(0) == width.cast_signed() && word(4) == height.cast_signed() && word(8) == x && word(12) == y);
    assert_eq!(i16::from_le_bytes([bytes[16], bytes[17]]), advance);
    assert!(bytes[18] == 0 && bytes[19] == 0);
}

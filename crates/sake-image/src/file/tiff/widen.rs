//! 2 ビットの画素の行を 4 ビットの行に広げる。

/// 幅 `width` の 2 ビットの行 `row` の値を `scale` 倍した 4 ビットの行。幅の外の半分は 0。
///
/// # 契約
/// - 後: 左の画素から上の桁に並ぶ `(width * 4).div_ceil(8)` バイト @test(two_bit_rows_are_widened)
pub(super) fn widened(row: &[u8], width: usize, scale: u8) -> Vec<u8> {
    let mut values = row.iter().flat_map(|&byte| [byte >> 6, (byte >> 4) & 3, (byte >> 2) & 3, byte & 3]).take(width).map(|value| value.wrapping_mul(scale) & 0xf);
    let mut wide = Vec::new();
    while let Some(high) = values.next() {
        let low = match values.next() {
            Some(low) => low,
            None => 0,
        };
        wide.push(high.wrapping_shl(4) | low);
    }
    wide
}

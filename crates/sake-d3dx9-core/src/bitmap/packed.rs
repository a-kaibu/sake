//! 一バイトに複数の索引を詰めた行。上の桁が左の画素。

/// 深さ `depth` (1・2・4・8 ビット) で詰めた `row` の、左から `width` 個の索引。
///
/// # 契約
/// - 拒む: 深さが 1・2・4・8 でないか、行が短ければ `None`
/// - 後: 索引は `width` 個で、どれも深さのビットに収まる @test(unpacked_indices_pack_back)
///
/// 篩型で絞らない: 行も幅もどの値でも (拒む)
#[must_use]
pub(super) fn unpack(row: &[u8], depth: u8, width: usize) -> Option<Vec<u8>> {
    let (per, mask): (u32, u8) = match depth {
        1 => (8, 1),
        2 => (4, 3),
        4 => (2, 15),
        8 => (1, u8::MAX),
        _ => return None,
    };
    let depth = u32::from(depth);
    let indices: Vec<u8> = row.iter().flat_map(|&byte| (0..per).rev().map(move |place| byte.unbounded_shr(place.saturating_mul(depth)) & mask)).take(width).collect();
    (indices.len() == width).then_some(indices)
}

#[cfg(test)]
mod tests;

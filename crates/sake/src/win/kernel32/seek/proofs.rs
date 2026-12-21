//! 64 ビットの位置の動かし方 (`moved`) の性質。Windows 実機との照合は guest/fileinfo.c の縦断試験。

use super::moved;

/// 動かした位置は、数としての和が 0 から 2^63 - 1 までのときだけあり、その和。
#[kani::proof]
fn seek_position() {
    let (origin, distance): (u64, i64) = (kani::any(), kani::any());
    let sum = origin as i128 + distance as i128;
    let expected = if sum >= 0 && sum <= i64::MAX as i128 { Some(sum as u64) } else { None };
    assert_eq!(moved(origin, distance), expected);
}

//! ファイルの位置の移動 ([`moved`]) の性質。Windows 実機との照合は guest/seek.c と guest/seekex.c の縦断試験。

use super::moved;

/// 64 ビットの全ての位置と動く長さで、答えは数の和で、0 以上で符号つきの 64 ビットに収まるときだけある。
#[kani::proof]
#[kani::unwind(1)]
fn seek_moves_within_signed_positions() {
    let origin: u64 = kani::any();
    let distance: i64 = kani::any();
    let sum = i128::from(origin) + i128::from(distance);
    match moved(origin, distance) {
        Some(position) => assert_eq!(i128::from(position), sum),
        None => assert!(sum < 0 || sum > i128::from(i64::MAX)),
    }
    assert_eq!(moved(origin, distance).is_some(), (0..=i128::from(i64::MAX)).contains(&sum));
}

//! 番号の答えの性質。CPU に依るビットの値そのものと Windows 実機との照合は guest/cpufeature.c の縦断試験。

use super::{bit, present};

/// 範囲: present の全 u32 の番号と bit の全ての語と位置。CPU に依らない番号 9・11・12・23 と 64 以上の答え。
#[kani::proof]
#[kani::unwind(2)]
fn processor_feature_rules() {
    let feature: u32 = kani::any();
    let answer = present(feature);
    // 測った CPU に依らない番号と、表の外。
    if feature >= 64 || feature == 11 {
        assert!(!answer);
    }
    if feature == 9 || feature == 12 || feature == 23 {
        assert!(answer);
    }
    let (value, at): (u32, u32) = (kani::any(), kani::any());
    assert_eq!(bit(value, at), at < 32 && (value >> (at & 31)) & 1 == 1);
}

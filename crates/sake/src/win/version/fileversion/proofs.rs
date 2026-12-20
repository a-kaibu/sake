//! 版の情報の入れ物の大きさ (`full_size`) の性質。Windows 実機との照合は guest/krkrpaths.c の縦断試験。

use super::full_size;

/// 資源の長さ (VS_VERSIONINFO の wLength は 16 ビット) の全てで、大きさは長さの 2 倍 + 4 ちょうど。
#[kani::proof]
#[kani::unwind(1)]
fn version_full_size() {
    let len: u16 = kani::any();
    assert_eq!(full_size(u32::from(len)), u32::from(len) * 2 + 4);
    let any: u32 = kani::any();
    assert!(full_size(any) >= 4);
}

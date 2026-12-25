//! 定数のバッファの範囲の検査。

use super::constants::fits;

/// 受けた範囲は 16 個の組に揃い、シェーダの読める数を超えない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_constant_ranges() {
    let [first, count]: [u32; 2] = kani::any();
    let aligned = first & 0xF == 0 && count & 0xF == 0;
    assert_eq!(fits([first, count]), aligned && u64::from(count) * 16 <= 0x1_0000);
}


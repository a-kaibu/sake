//! レイヤーの覆う割合の証明。

use super::coverage;
use crate::scan::level;

/// 64 の点のどの数でも、塗る割合のバイトから数が戻り、(n * 1020 + 127) >> 8 になる。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_layer_levels() {
    let points: u32 = kani::any();
    kani::assume(points <= 64);
    assert!(u32::from(coverage(level(points))) == (points * 1020 + 127) >> 8);
}

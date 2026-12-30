//! テクスチャの段の書き込みの証明。

use super::written;

/// テクスチャのステージの書き込み: 任意のステートで自らを必ず書き、他を書くのは ADDRESS (12) の両軸だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_stage_writes() {
    let index: u32 = kani::any();
    let [own, u, v] = written(index);
    assert_eq!(own, Some(index));
    assert_eq!((u, v), if index == 12 { (Some(13), Some(14)) } else { (None, None) });
}

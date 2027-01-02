//! 単精度への丸めの証明。

use super::narrow;

/// 範囲: 倍精度の全てのビット列。処理系の単精度への変換と同じ (NaN どうしは同じとみなす)。
#[kani::proof]
#[kani::unwind(1)]
fn num_narrow() {
    let value = f64::from_bits(kani::any());
    let (made, host) = (narrow(value), value as f32);
    assert!(made.to_bits() == host.to_bits() || (made.is_nan() && host.is_nan()));
}

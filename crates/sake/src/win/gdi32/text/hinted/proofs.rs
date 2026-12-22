//! 命令を実行した輪郭の座標の証明。

use super::{UNITS, units};

/// 全ての f32 のビットで、答えがあればその 1/128 が元の値とちょうど等しいこと、1/128 画素の倍数で大きさが 256 画素より小さい値には必ず答えること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_hinted_units() {
    let pixels = f32::from_bits(kani::any());
    if let Some(found) = units(pixels) {
        assert!(found.unsigned_abs() < 1 << 24);
        // 2^24 より小さい整数と 128 倍は f64 でちょうど表せる。
        let found = i32::try_from(found).unwrap();
        assert!(f64::from(found) == f64::from(pixels) * 128.0);
    }
    let steps: i16 = kani::any();
    assert_eq!(units(f32::from(steps) / 128.0), Some(i64::from(steps)));
    assert_eq!(UNITS, 128);
}

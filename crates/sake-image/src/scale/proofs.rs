//! 大きさの変換の整数の丸めの Kani の証明。

use super::{byte, divided, held, high_half};

/// 掛けるのは上の半分、割るのは切り捨てて 65535 で止める。透明度が 0 なら 0、65535 なら値のまま。
#[kani::proof]
#[kani::unwind(1)]
fn halves_multiply_and_divide() {
    let (value, alpha): (u16, u16) = kani::any();
    let product = u32::from(value) * u32::from(alpha);
    assert!(u32::from(high_half(product)) == product >> 16);
    if alpha == 0 {
        assert!(divided(value, alpha) == 0);
    }
    if alpha == u16::MAX {
        assert!(divided(value, alpha) == value);
    }
}

/// 止めた値は 0 から 255 で、間の値は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn sums_are_held_to_bytes() {
    let value: i32 = kani::any();
    let kept = held(value);
    assert!((0..=255).contains(&kept) && (kept == value) == (0..=255).contains(&value));
    assert!(i32::from(byte(kept)) == kept);
}

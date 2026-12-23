//! OleLoadPicture の JPEG の復号の、値の規則の証明 (cargo kani)。

use super::bits::extend;
use super::idct::range_limit;

/// `size` ビットの差は、上位のビットが立てばそのまま、立たなければ負で、大きさが 2^(size - 1) 以上 2^size 未満になる。0 ビットは 0。
/// 0 から 15 ビットの全ての値。
#[kani::proof]
#[kani::unwind(1)]
fn ole_picture_coefficients() {
    let (value, size): (i32, u8) = (kani::any(), kani::any());
    kani::assume(size <= 15 && value >= 0 && value < 1 << size);
    let got = extend(value, size);
    if size == 0 {
        assert_eq!(got, 0);
    } else {
        assert_eq!(got > 0, value >> (size - 1) == 1);
        assert!(got.abs() >> (size - 1) == 1);
        assert_eq!(if got > 0 { got } else { got + (1 << size) - 1 }, value);
    }
}

/// 逆 DCT の後の、-512 から 511 の値は、128 を足して 0 から 255 に切り詰めた標本になる。
#[kani::proof]
#[kani::unwind(1)]
fn ole_picture_samples() {
    let x: i32 = kani::any();
    kani::assume((-512..512).contains(&x));
    assert_eq!(i32::from(range_limit(x)), (x + 128).clamp(0, 255));
}

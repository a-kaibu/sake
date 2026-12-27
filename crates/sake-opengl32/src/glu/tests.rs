//! 決まった入力と性質で確かめる。

use super::*;

#[test]
fn angles_use_the_x87_pi() {
    assert_eq!(x87(core::f64::consts::FRAC_PI_2, Function::Cos).to_bits(), 0x3c91_a600_0000_0000);
}

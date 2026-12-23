//! 整数を単精度へ丸める試験。

use super::{real, signed};

#[test]
fn reals_are_the_nearest() {
    for (value, expected) in [
        (0, 0.0),
        (1, 1.0),
        (0xff_ffff, 16_777_215.0),
        (0x100_0001, 16_777_216.0),
        (0x100_0003, 16_777_220.0),
        (0xffff_ffff, 4_294_967_296.0),
        (1 << 48, 281_474_976_710_656.0),
        ((1 << 48) + (1 << 24), 281_474_976_710_656.0),
        ((1 << 48) + (1 << 24) + 1, 281_475_010_265_088.0),
    ] {
        assert_eq!(real(value).to_bits(), f32::to_bits(expected), "{value}");
    }
    assert_eq!(signed(-3).to_bits(), f32::to_bits(-3.0));
}

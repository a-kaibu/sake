//! このモジュールの試験。

use super::Sse;

/// XMM の番号ごとに書いた値を、その番号でだけ読める (他の番号は変わらない)。
#[test]
fn each_xmm_register_holds_its_own_value() {
    let mut sse = Sse::INIT;
    for i in 0u8..8 {
        sse.set_xmm(i % 8, u128::from(i) << 100 | 0x1234_5678);
    }
    for i in 0u8..8 {
        assert_eq!(sse.reg(i % 8), u128::from(i) << 100 | 0x1234_5678, "XMM{i}");
        assert_eq!(sse.xmm[usize::from(i)], u128::from(i) << 100 | 0x1234_5678);
    }
}

use super::{S3, S5, S7, S9, S15, S65535, single};

/// 全ての量子化と倍率で、1 段の大きさは 65536 / 段の数 * 2^(1 - 符号/3)。丸めは表の小数 9 桁と単精度の仮数の分だけ。
#[test]
fn scales_fall_by_a_third_of_a_power() {
    let fine = (4..=16).map(|bits| single(u16::MAX >> (16 - bits), bits));
    for steps in [S3, S5, S7, S9].into_iter().chain(fine) {
        for code in 0_u8..63 {
            let exact = libm::exp2(1.0 - f64::from(code) / 3.0) * 65_536.0 / f64::from(steps.levels);
            let cover = f64::from(u32::from(steps.levels).next_power_of_two());
            let unit = f64::from(steps.unit(u32::from(code)));
            assert!((unit - exact).abs() <= 0.5e-9 * 65_536.0 / cover + exact * libm::exp2(-24.0), "{steps:?} の {code}: {unit} と {exact}");
        }
        assert_eq!(steps.unit(63).to_bits(), 0);
    }
    assert!((S15.centred(0) + 7.0).abs() < f32::EPSILON && (S65535.centred(65_534) - 32_767.0).abs() < f32::EPSILON);
}

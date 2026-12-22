use super::{BANDS, Kernel, decimal, narrow, sample, terms};
use proptest::prelude::ProptestConfig;
use proptest::{prop_assert_eq, proptest};

#[test]
fn samples_round_to_even_and_saturate() {
    let cases = [(0.0, 0), (0.5, 0), (1.5, 2), (-0.5, 0), (-1.5, -2), (-2.5, -2), (136.5, 136), (32_766.5, 32_766), (32_767.4, 32_767), (1.0e9, i16::MAX), (-32_768.4, i16::MIN), (-1.0e9, i16::MIN)];
    for (value, expected) in cases {
        assert_eq!(sample(value), expected, "{value}");
    }
    for value in i16::MIN..=i16::MAX {
        assert_eq!(sample(f32::from(value)), value);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]
    /// 十進の書き方を単精度として読んだ値 (標準ライブラリの正しい丸め) と同じ。
    #[test]
    fn narrow_is_the_nearest_single(digits in -4_000_000_000_i64..4_000_000_000) {
        let text = format!("{digits}e-9");
        let value: f64 = text.parse().unwrap_or(f64::NAN);
        prop_assert_eq!(Ok(narrow(value)), text.parse());
        prop_assert_eq!(decimal(value), narrow(value));
        // 二つの単精度の数の中央は、仮数の偶数の方。
        let single = narrow(value).abs() + 1.0;
        let next = f32::from_bits(single.to_bits().wrapping_add(1));
        let even = if single.to_bits().is_multiple_of(2) { single } else { next };
        prop_assert_eq!(narrow(f64::midpoint(f64::from(single), f64::from(next))), even);
    }
}

/// 一つの副帯域だけが 1 のとき、V は合成の行列 cos((16 + i)(2k + 1)π/64) の列になる。
#[test]
fn terms_are_the_matrix() {
    let kernel = Kernel::new();
    assert_eq!((kernel.rows.len(), kernel.window.len()), (16, 16));
    for band in 0_u8..32 {
        let mut bands = [0.0; BANDS];
        if let Some(value) = bands.get_mut(usize::from(band)) {
            *value = 1.0;
        }
        for (at, value) in (0_u8..64).zip(terms(&bands, &kernel.rows).as_flattened()) {
            let exact = libm::cos(f64::from(16 + at) * f64::from(2 * band + 1) * std::f64::consts::PI / 64.0);
            assert!((f64::from(*value) - exact).abs() < 1.0e-6, "副帯域 {band} の {at}: {value} と {exact}");
        }
    }
}

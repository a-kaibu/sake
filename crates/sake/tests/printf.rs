//! 縦断シナリオ: C のランタイムの書式つきの書き出し (`guest/printf.c`)。整数の印・幅・精度・大きさ、文字列、%n、
//! 浮動小数点数。偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/printf.golden`) と同じ。golden の擬似乱数の double の行は、値の正確な展開から
//! 求めた msvcrt の有効数字 17 桁 (18 桁目で四捨五入) とも一致する。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod printf {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{PRINTF, PRINTF_EXIT, PRINTF_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(PRINTF, PRINTF_GOLDEN, PRINTF_EXIT, behavior)
    }

    /// ゲストの擬似乱数の列 (guest/printf.c の random_doubles と同じ)。
    fn random_doubles() -> Vec<f64> {
        let mut seed: u32 = 12345;
        let mut next = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            seed
        };
        (0..64)
            .map(|_| {
                let mut high = next();
                let low = next();
                if (high >> 20) & 0x7FF == 0x7FF {
                    high &= !0x0010_0000;
                }
                f64::from_bits(u64::from(high) << 32 | u64::from(low))
            })
            .collect()
    }

    /// msvcrt の `%.16e`: 正確な展開の 18 桁目で四捨五入した有効数字 17 桁と、3 桁の指数。
    fn msvcrt_e16(value: f64) -> String {
        // 71 桁の正しく丸めた展開の先頭 18 桁は、正確な展開を 18 桁で切ったものと同じ (19 桁目から先が
        // 全て 9 で繰り上がる値はこの列に無い)。
        let exact = format!("{:.70e}", value.abs());
        let (mantissa, exponent) = exact.split_once('e').unwrap_or((&exact, "0"));
        let mut digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).take(18).collect();
        let mut exponent: i32 = exponent.parse().unwrap_or(0);
        let round_up = digits.get(17).is_some_and(|&digit| digit >= b'5');
        digits.truncate(17);
        if round_up {
            let mut at = digits.len();
            loop {
                if at == 0 {
                    digits.insert(0, b'1');
                    digits.truncate(17);
                    exponent = exponent.saturating_add(1);
                    break;
                }
                at = at.saturating_sub(1);
                if let Some(digit) = digits.get_mut(at) {
                    if *digit == b'9' {
                        *digit = b'0';
                    } else {
                        *digit = digit.saturating_add(1);
                        break;
                    }
                }
            }
        }
        let text: String = digits.iter().map(|&digit| char::from(digit)).collect();
        let (first, rest) = text.split_at(1);
        let sign = if value.is_sign_negative() { "-" } else { "" };
        let exponent_sign = if exponent < 0 { '-' } else { '+' };
        format!("{sign}{first}.{rest}e{exponent_sign}{:03}", exponent.abs())
    }

    #[test]
    fn the_random_doubles_have_the_exact_digits() {
        let golden = String::from_utf8_lossy(PRINTF_GOLDEN);
        let written: Vec<&str> = golden.lines().filter_map(|line| line.strip_prefix("r=")).collect();
        let expected: Vec<String> = random_doubles().into_iter().map(msvcrt_e16).collect();
        assert_eq!(written, expected);
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、書式つきの書き出しは同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }
    }
}

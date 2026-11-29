//! 縦断シナリオ: 文字から浮動小数点数 (atof、`guest/atof.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/atof.golden`) と同じ。golden の擬似乱数の数字の列の行は、先頭の有効数字 21 桁で
//! 切った値を正しく丸めた double (Rust の `str::parse`) とも一致する。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod atof {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{ATOF, ATOF_EXIT, ATOF_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(ATOF, ATOF_GOLDEN, ATOF_EXIT, behavior)
    }

    /// msvcrt の atof の値: 有効数字の先頭 21 桁だけを使い、残りの桁は位置だけを数えて、正しく丸める。
    fn msvcrt_atof(text: &str) -> Option<u64> {
        let (mantissa, exponent) = text.split_once('e')?;
        let mut power: i64 = exponent.parse().ok()?;
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let mut digits = String::new();
        for (index, digit) in whole.chars().chain(fraction.chars()).enumerate() {
            let in_fraction = index >= whole.len();
            if digits.is_empty() && digit == '0' {
                if in_fraction {
                    power = power.saturating_sub(1);
                }
            } else if digits.len() < 21 {
                digits.push(digit);
                if in_fraction {
                    power = power.saturating_sub(1);
                }
            } else if !in_fraction {
                power = power.saturating_add(1);
            }
        }
        if digits.is_empty() {
            return Some(0);
        }
        format!("{digits}e{power}").parse::<f64>().ok().map(f64::to_bits)
    }

    #[test]
    fn the_random_texts_round_their_first_21_digits() {
        let golden = String::from_utf8_lossy(ATOF_GOLDEN);
        let mut checked = 0_u32;
        for line in golden.lines().filter_map(|line| line.strip_prefix("r=[")) {
            let Some((text, rest)) = line.split_once("] ") else {
                panic!("読めない行: {line}");
            };
            let written = rest.split(' ').next().and_then(|hex| u64::from_str_radix(hex, 16).ok());
            assert_eq!(written, msvcrt_atof(text), "{text}");
            checked = checked.saturating_add(1);
        }
        assert_eq!(checked, 64);
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、atof の値は同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }
    }
}

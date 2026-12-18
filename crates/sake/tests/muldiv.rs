//! 縦断シナリオ: MulDiv (`guest/muldiv.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/muldiv.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod muldiv {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{MULDIV, MULDIV_EXIT, MULDIV_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(MULDIV, MULDIV_GOLDEN, MULDIV_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、標準出力と終了コードは同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }
    }

    /// INT_MIN を含まない数では、MulDiv は正確な商を 0 から遠い側へ丸めた値 (絶対値が 0x7FFFFFFF を
    /// 超えるか c が 0 なら -1)。golden の 19 個の数の組の外の数でも、仕様の言葉どおりに丸める。
    fn rounded(a: i32, b: i32, c: i32) -> i32 {
        if c == 0 {
            return -1;
        }
        // i128 には 32 ビットの数の積と、その 2 倍が収まる。
        let (product, divisor) = (i128::from(a).wrapping_mul(i128::from(b)), i128::from(c));
        let Some(magnitude) = product.abs().wrapping_mul(2).wrapping_add(divisor.abs()).checked_div(divisor.abs().wrapping_mul(2)) else {
            return -1;
        };
        let signed = if (product < 0) != (divisor < 0) { magnitude.wrapping_neg() } else { magnitude };
        i32::try_from(signed).ok().filter(|value| *value != i32::MIN).unwrap_or(-1)
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 4096, ..ProptestConfig::default() })]

        #[test]
        fn rounds_half_away_from_zero_without_int_min(a in (i32::MIN + 1)..=i32::MAX, b in (i32::MIN + 1)..=i32::MAX, c in (i32::MIN + 1)..=i32::MAX) {
            prop_assert_eq!(sake::win::kernel32::muldiv::mul_div(a, b, c), rounded(a, b, c));
        }
    }
}

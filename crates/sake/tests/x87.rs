//! 縦断シナリオ: x87 (`guest/x87.c`)。起動したスレッドと作ったスレッドの x87 の初めの状態、既定の
//! 精度 (53 ビット) での double の計算、精度と丸めの切り替え、隠した例外のフラグ、整数との変換、
//! 比較。偽のホストの様々な振る舞いの下で、標準出力と終了コードが Windows 実機
//! (`guest/x87.golden`) と同じで、終わった後に資源が残らない。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod x87 {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{X87, X87_EXIT, X87_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(X87, X87_GOLDEN, X87_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、x87 の結果は同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }
    }
}

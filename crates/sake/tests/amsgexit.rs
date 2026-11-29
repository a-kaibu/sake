//! 縦断シナリオ: 実行時のエラーで終わること (_amsg_exit、`guest/amsgexit.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力・標準エラー・終了コードが
//! Windows 実機 (`guest/amsgexit.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod amsgexit {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{AMSGEXIT, AMSGEXIT_EXIT, AMSGEXIT_GOLDEN, AMSGEXIT_STDERR};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows_with_stderr(AMSGEXIT, AMSGEXIT_GOLDEN, AMSGEXIT_STDERR, AMSGEXIT_EXIT, behavior)
    }

    /// 標準エラーを空と見なす比べ方では一致しない (標準エラーの比べ方が効いている)。
    #[test]
    fn the_stderr_is_compared() {
        let empty = super::scenario::matches_windows(AMSGEXIT, AMSGEXIT_GOLDEN, AMSGEXIT_EXIT, Behavior::default());
        assert!(empty.is_err_and(|why| why.starts_with("標準エラーが違う")));
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、標準出力・標準エラー・終了コードは同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }
    }
}

//! 縦断シナリオ: 異常な終わり (abort、`guest/abort.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力・標準エラー・終了コードが
//! Windows 実機 (`guest/abort.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod abort {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{ABORT, ABORT_EXIT, ABORT_GOLDEN, ABORT_STDERR};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        // Windows の標準エラーは空 (guest/abort.stderr)。空の標準エラーと比べる。
        super::scenario::matches_windows(ABORT, ABORT_GOLDEN, ABORT_EXIT, behavior)
    }

    /// 標準エラーに文を書く msvcrt (VC の abort の _RT_ABORT) とは一致しない (Windows の msvcrt は書かない)。
    #[test]
    fn the_stderr_is_compared() {
        assert!(ABORT_STDERR.is_empty());
        let written = super::scenario::matches_windows_with_stderr(ABORT, ABORT_GOLDEN, b"\r\nabnormal program termination\r\n", ABORT_EXIT, Behavior::default());
        assert!(written.is_err_and(|why| why.starts_with("標準エラーが違う")));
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

//! 縦断シナリオ: SSE・SSE2 の命令・MXCSR・#XM と #GP の例外・FXSAVE (`guest/sse.c`、`guest/xmunhandled.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/sse.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod sse {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{SSE, SSE_EXIT, SSE_GOLDEN, XMUNHANDLED, XMUNHANDLED_EXIT, XMUNHANDLED_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(SSE, SSE_GOLDEN, SSE_EXIT, behavior)
    }

    /// 処理されなかった #XM は、例外の番号 (STATUS_FLOAT_MULTIPLE_TRAPS) を終了コードにしてプロセスを終える
    /// (`guest/xmunhandled.c`)。
    #[test]
    fn an_unhandled_simd_exception_ends_the_process_like_windows() {
        assert_eq!(super::scenario::matches_windows(XMUNHANDLED, XMUNHANDLED_GOLDEN, XMUNHANDLED_EXIT, Behavior::default()), Ok(()));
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
}

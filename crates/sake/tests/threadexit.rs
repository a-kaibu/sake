//! 縦断シナリオ: スレッドを終えること (`guest/threadexit.c`)。ExitThread、_beginthreadex と _endthreadex、
//! 最後のスレッドの ExitThread。偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/threadexit.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod threadexit {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{THREADEXIT, THREADEXIT_EXIT, THREADEXIT_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(THREADEXIT, THREADEXIT_GOLDEN, THREADEXIT_EXIT, behavior)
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

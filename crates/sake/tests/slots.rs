//! 縦断シナリオ: スレッドごとの記憶域の番号 (`guest/slots.c`)。新しい番号の値、スレッドごとの値、解放と取り直し、
//! 範囲の外の番号、使い切り、番号 64 からの値。偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/slots.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod slots {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{SLOTS, SLOTS_EXIT, SLOTS_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(SLOTS, SLOTS_GOLDEN, SLOTS_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、番号の振る舞いは同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }
    }
}

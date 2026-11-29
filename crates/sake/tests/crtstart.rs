//! 縦断シナリオ: C のランタイムの起動と終わり (`guest/crtstart.c`)。コマンド行の分け方、環境、_initterm、exit。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/crtstart.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod crtstart {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{CRTSTART, CRTSTART_EXIT, CRTSTART_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(CRTSTART, CRTSTART_GOLDEN, CRTSTART_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、起動と終わりは同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }
    }
}

//! 縦断シナリオ: ミキサー (mixerGetNumDevs・mixerOpen・mixerGetDevCapsA・mixerGetLineInfoA・mixerClose) (`guest/mixer.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/mixer.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod mixer {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{MIXER, MIXER_EXIT, MIXER_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(MIXER, MIXER_GOLDEN, MIXER_EXIT, behavior)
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

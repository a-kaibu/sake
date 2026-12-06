//! 縦断シナリオ: ASCII でない実行ファイルの名前 (`guest/exename.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/exename.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod exename {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake::run::{ExeName, Program};
    use sake_testkit::{EXENAME, EXENAME_EXIT, EXENAME_FILE, EXENAME_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        // CI は Windows 実機でこの名前に写して動かす (scripts/ci/windows.sh の names)。
        let name = ExeName::new(EXENAME_FILE).ok_or("名前")?;
        super::scenario::matches_windows(Program::exe(EXENAME).named(name), EXENAME_GOLDEN, EXENAME_EXIT, behavior)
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

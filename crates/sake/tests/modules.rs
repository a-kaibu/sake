//! 縦断シナリオ: モジュールと起動の情報 (GetModuleHandleA/W・SetUnhandledExceptionFilter・GetStartupInfoA、`guest/modules.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/modules.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod modules {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake::run::{ExeName, Program};
    use sake_testkit::{MODULES, MODULES_EXIT, MODULES_GOLDEN};

    /// Windows 実機と同じ名前 (scripts/ci/windows.sh の modules.exe) で動かす。
    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        let name = ExeName::new("modules.exe").ok_or("名前")?;
        super::scenario::matches_windows(Program::exe(MODULES).named(name), MODULES_GOLDEN, MODULES_EXIT, behavior)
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

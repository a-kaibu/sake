//! 縦断シナリオ: 地域の情報 (`guest/nls.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/nls.golden`、1252 の設定で動かす) と同じ。既定の設定 (932) では既定の
//! 地域は日本語 (日本)。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;
#[cfg(test)]
#[path = "common/defaults.rs"]
mod defaults;

#[cfg(test)]
mod nls {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{NLS, NLS_EXIT, NLS_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(NLS, NLS_GOLDEN, NLS_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    /// 既定の設定では、既定の地域は日本語 (日本) で、ANSI のコードページは 932。
    #[test]
    fn the_default_code_page_is_japanese() {
        assert_eq!(super::defaults::default_settings_print(NLS, NLS_EXIT, &["user.ansicp.w=0x00000004 error=0x000004d2 data=39333200cccccccccccccccc", "system.iso639.w=0x00000003 error=0x000004d2 data=6a6100cccccccccccccccccc"]), Ok(()));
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

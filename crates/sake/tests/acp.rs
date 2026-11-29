//! 縦断シナリオ: 既定の ANSI コードページ (`guest/acp.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/acp.golden`、1252 の設定で動かす) と同じ。既定の設定 (932) では GetACP と
//! CP_ACP は 932 を指す。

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
mod acp {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{ACP, ACP_EXIT, ACP_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(ACP, ACP_GOLDEN, ACP_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    /// 既定の設定では、GetACP と CP_ACP・CP_THREAD_ACP は 932 (先行バイトの 0x81 を持つ二バイトの
    /// コードページ) を指す。
    #[test]
    fn the_default_code_page_is_japanese() {
        assert_eq!(super::defaults::default_settings_print(ACP, ACP_EXIT, &["acp=0x000003a4 error=0x000004d2", "acp.max=0x00000002", "cpinfo.acp.same=0x00000001", "cpinfo.thread_acp.same=0x00000001", "lead.acp.81=0x00000001 error=0x000004d2", "lead.acp.41=0x00000000 error=0x000004d2"]), Ok(()));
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

//! 縦断シナリオ: 多バイトの文字の種類 (`guest/mbcs.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/mbcs.golden`、1252 の設定で動かす) と同じ。既定の設定 (932) では始まりの
//! 多バイトのコードページは 932。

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
mod mbcs {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{MBCS, MBCS_EXIT, MBCS_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(MBCS, MBCS_GOLDEN, MBCS_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    /// 既定の設定では、始まりの多バイトのコードページは 932 で、0x81 は先行バイト。
    #[test]
    fn the_default_code_page_is_japanese() {
        assert_eq!(super::defaults::default_settings_print(MBCS, MBCS_EXIT, &["start.same_as_acp=0x00000001", "start.lead.81=0x00000004", "ansi.same_as_acp=0x00000001"]), Ok(()));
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

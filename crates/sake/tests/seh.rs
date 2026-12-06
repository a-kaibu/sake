//! 縦断シナリオ: 構造化例外 (SEH) の配送 (`guest/seh.h` と `guest/seh*.c`)。FS:[0] に積んだハンドラが
//! Windows と同じ順と引数で呼ばれ、その答えで続けるか、次へ進むか、巻き戻すか、プロセスが例外の番号で
//! 終わる。標準出力と終了コードが Windows 実機 (`guest/seh*.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod seh {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit as kit;

    /// ハンドラが処理して最後まで進むゲスト (ゲスト、golden、終了コード)。sehbottom は底の登録のハンドラを直に呼ぶ。
    /// sehunwindro は書けない記録で、sehbadtarget は連なりに無い行き先で RtlUnwind を呼び、上がった例外から抜け出す。
    const HANDLED: [(&[u8], &[u8], u32); 6] = [
        (kit::SEH, kit::SEH_GOLDEN, kit::HEADLESS_EXIT),
        (kit::SEHBOTTOM, kit::SEHBOTTOM_GOLDEN, kit::SEHBOTTOM_EXIT),
        (kit::SEHREFUSE, kit::SEHREFUSE_GOLDEN, kit::SEHREFUSE_EXIT),
        (kit::SEHDISPOSITION, kit::SEHDISPOSITION_GOLDEN, kit::SEHDISPOSITION_EXIT),
        (kit::SEHUNWINDRO, kit::SEHUNWINDRO_GOLDEN, kit::SEHUNWINDRO_EXIT),
        (kit::SEHBADTARGET, kit::SEHBADTARGET_GOLDEN, kit::SEHBADTARGET_EXIT),
    ];

    /// 処理されずに例外の番号で終わるゲスト: 底のハンドラが未処理の例外の関数を呼んで巻き戻す
    /// (sehunhandled、sehsearch) か、底に届かない (SafeSEH の表に無い、NO_SEH の像のハンドラ)。
    const UNHANDLED: [(&[u8], &[u8], u32); 4] = [
        (kit::SEHUNHANDLED, kit::SEHUNHANDLED_GOLDEN, kit::SEHUNHANDLED_EXIT),
        (kit::SEHSEARCH, kit::SEHSEARCH_GOLDEN, kit::SEHSEARCH_EXIT),
        (kit::SEHSAFE, kit::SEHSAFE_GOLDEN, kit::SEHSAFE_EXIT),
        (kit::SEHNOSEH, kit::SEHNOSEH_GOLDEN, kit::SEHNOSEH_EXIT),
    ];

    fn matches_windows(guests: &[(&[u8], &[u8], u32)], behavior: Behavior) -> Result<(), String> {
        for (guest, golden, exit) in guests {
            super::scenario::matches_windows(*guest, *golden, *exit, behavior)?;
        }
        Ok(())
    }

    #[test]
    fn the_seh_scenario_matches_windows() {
        assert_eq!(matches_windows(&HANDLED, Behavior::default()), Ok(()));
    }

    #[test]
    fn the_unhandled_seh_scenarios_match_windows() {
        assert_eq!(matches_windows(&UNHANDLED, Behavior::default()), Ok(()));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 2, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、標準出力と終了コードは同じ。
        #[test]
        fn any_working_host_runs_the_seh_scenarios_like_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(&HANDLED, behavior), Ok(()));
            prop_assert_eq!(matches_windows(&UNHANDLED, behavior), Ok(()));
        }
    }
}

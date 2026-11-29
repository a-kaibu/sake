//! 縦断シナリオ: C のランタイム (`guest/crt.c`、msvcrt.dll)。メモリと文字列の関数、"C" のロケールの
//! 文字の種類、確保。sake の msvcrt.dll (sake-crt) で動かした標準出力と終了コードが、Windows 実機で
//! OS の msvcrt.dll を使ったもの (`guest/crt.golden`) と同じで、偽のホストの様々な振る舞いの下でも
//! 変わらない。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod crt {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit::{CRT, CRT_EXIT, CRT_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(CRT, CRT_GOLDEN, CRT_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、crt の結果は同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }
    }
}

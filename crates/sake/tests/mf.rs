//! 縦断シナリオ: 待つ x87 の例外 (#MF、`guest/mf.h` と `guest/mf*.c`)。
//! 隠していない例外を待たせて待つ命令を始めると、立てた例外の順位で決まる STATUS_FLOAT_* の例外になり、
//! 処理されずにプロセスがその番号で終わる。標準出力と終了コードが Windows 実機 (`guest/mf*.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod mf {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake_testkit as kit;

    /// (ゲスト、golden、終了コード)。立てる例外の順位の高い順。
    const GUESTS: [(&[u8], &[u8], u32); 7] = [
        (kit::MFSTACK, kit::MFSTACK_GOLDEN, kit::MFSTACK_EXIT),
        (kit::MFINVALID, kit::MFINVALID_GOLDEN, kit::MFINVALID_EXIT),
        (kit::MFZERO, kit::MFZERO_GOLDEN, kit::MFZERO_EXIT),
        (kit::MFDENORMAL, kit::MFDENORMAL_GOLDEN, kit::MFDENORMAL_EXIT),
        (kit::MFOVERFLOW, kit::MFOVERFLOW_GOLDEN, kit::MFOVERFLOW_EXIT),
        (kit::MFUNDERFLOW, kit::MFUNDERFLOW_GOLDEN, kit::MFUNDERFLOW_EXIT),
        (kit::MFINEXACT, kit::MFINEXACT_GOLDEN, kit::MFINEXACT_EXIT),
    ];

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        for (guest, golden, exit) in GUESTS {
            super::scenario::matches_windows(guest, golden, exit, behavior)?;
        }
        Ok(())
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    /// 七つのゲストの終了コードは全て違う (どの順位も確かめる)。
    #[test]
    fn every_guest_ends_with_its_own_exception() {
        let mut codes: Vec<u32> = GUESTS.iter().map(|&(_, _, exit)| exit).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), GUESTS.len());
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 2, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、標準出力と終了コードは同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }
    }
}

//! DirectDraw 7 の照会 (guest/ddcaps.c と sake::win::ddraw)。
//!
//! 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (guest/ddcaps.golden) と同じ。

#[cfg(test)]
mod ddcaps {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDCAPS, DDCAPS_EXIT, DDCAPS_GOLDEN};

    #[test]
    fn the_ddcaps_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDCAPS, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDCAPS_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDCAPS_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}

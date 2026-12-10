//! DirectDraw 7 の列挙と残量の照会 (guest/ddenum.c と sake::win::ddraw)。
//!
//! 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (guest/ddenum.golden) と同じ。

#[cfg(test)]
mod ddenum {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDENUM, DDENUM_EXIT, DDENUM_GOLDEN};

    #[test]
    fn the_ddenum_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDENUM, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDENUM_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDENUM_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}

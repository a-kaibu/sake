//! DirectDraw の拡大と縮小の写像 (guest/ddstretch.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/ddstretch.golden`) と同じ。

#[cfg(test)]
mod ddstretch {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{DDSTRETCH, DDSTRETCH_EXIT, DDSTRETCH_GOLDEN};

    #[test]
    fn the_ddstretch_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, DDSTRETCH, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: DDSTRETCH_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(DDSTRETCH_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}

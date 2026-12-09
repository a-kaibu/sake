//! GDI のPolygon (guest/gdirect.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdirect.golden`) と同じ。

#[cfg(test)]
mod gdirect {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIRECT, GDIRECT_EXIT, GDIRECT_GOLDEN};

    #[test]
    fn the_gdirect_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIRECT, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIRECT_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIRECT_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}

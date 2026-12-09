//! GDI のPolygon (guest/gdistretch.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdistretch.golden`) と同じ。

#[cfg(test)]
mod gdistretch {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDISTRETCH, GDISTRETCH_EXIT, GDISTRETCH_GOLDEN};

    #[test]
    fn the_gdistretch_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDISTRETCH, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDISTRETCH_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDISTRETCH_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}

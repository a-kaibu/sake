//! GDI のPolygon (guest/gdiget.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdiget.golden`) と同じ。

#[cfg(test)]
mod gdiget {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIGET, GDIGET_EXIT, GDIGET_GOLDEN};

    #[test]
    fn the_gdiget_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIGET, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIGET_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIGET_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}

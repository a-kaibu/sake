//! GDI のPolygon (guest/gdiframe.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdiframe.golden`) と同じ。

#[cfg(test)]
mod gdiframe {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIFRAME, GDIFRAME_EXIT, GDIFRAME_GOLDEN};

    #[test]
    fn the_gdiframe_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIFRAME, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIFRAME_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIFRAME_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}

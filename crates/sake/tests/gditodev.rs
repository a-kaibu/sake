//! GDI のPolygon (guest/gditodev.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gditodev.golden`) と同じ。

#[cfg(test)]
mod gditodev {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDITODEV, GDITODEV_EXIT, GDITODEV_GOLDEN};

    #[test]
    fn the_gditodev_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDITODEV, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDITODEV_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDITODEV_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}

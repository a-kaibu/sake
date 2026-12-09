//! GDI のPolygon (guest/gdirgn2.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdirgn2.golden`) と同じ。

#[cfg(test)]
mod gdirgn2 {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIRGN2, GDIRGN2_EXIT, GDIRGN2_GOLDEN};

    #[test]
    fn the_gdirgn2_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIRGN2, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIRGN2_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIRGN2_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}

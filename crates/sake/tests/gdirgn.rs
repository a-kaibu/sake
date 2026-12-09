//! GDI のPolygon (guest/gdirgn.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdirgn.golden`) と同じ。

#[cfg(test)]
mod gdirgn {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIRGN, GDIRGN_EXIT, GDIRGN_GOLDEN};

    #[test]
    fn the_gdirgn_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIRGN, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIRGN_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIRGN_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}

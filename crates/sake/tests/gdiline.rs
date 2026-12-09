//! GDI のLineTo (guest/gdiline.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdiline.golden`) と同じ。

#[cfg(test)]
mod gdiline {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDILINE, GDILINE_EXIT, GDILINE_GOLDEN};

    #[test]
    fn the_gdiline_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDILINE, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDILINE_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDILINE_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}
